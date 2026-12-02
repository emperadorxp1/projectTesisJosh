//! Adaptador de transcripción en tiempo real de OpenAI (WebSocket).
//!
//! Verificado en la documentación oficial el 2026-12-02 (ver DECISIONS.md, D-008):
//! - URL `wss://api.openai.com/v1/realtime?intent=transcription` (sin `model`), cabecera
//!   `Authorization: Bearer <clave>`.
//! - `session.update` con `session.type = "transcription"`; audio `audio/pcm` a 24 kHz,
//!   PCM16 mono little-endian, enviado en base64 con `input_audio_buffer.append`.
//! - `gpt-live-transcribe` no admite VAD del servidor (`turn_detection: null`): el cliente cierra
//!   cada turno con `input_audio_buffer.commit` (ver `turns.rs`).
//! - Eventos: `conversation.item.input_audio_transcription.delta` / `.completed` / `.failed`,
//!   `input_audio_buffer.committed`, `error`. Los finales de distintos turnos pueden llegar
//!   desordenados: se asocian por `item_id`.

use std::collections::{HashMap, VecDeque};
use std::io::ErrorKind;
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::resample::LinearResampler;
use crate::transcriber::{Transcriber, TranscriptEvent};
use crate::turns::{GateAction, TurnConfig, TurnGate};

pub const REALTIME_URL: &str = "wss://api.openai.com/v1/realtime?intent=transcription";
pub const SAMPLE_RATE: u32 = 24_000;
pub const DEFAULT_MODEL: &str = "gpt-live-transcribe";

#[derive(Debug, Clone)]
pub struct OpenAiConfig {
    pub model: String,
    /// Códigos ISO 639-1 (p. ej. "es", "en").
    pub languages: Vec<String>,
}

impl Default for OpenAiConfig {
    fn default() -> Self {
        Self {
            model: DEFAULT_MODEL.into(),
            languages: vec!["es".into()],
        }
    }
}

// ---------- Mensajes (funciones puras, testeables) ----------

pub fn session_update(cfg: &OpenAiConfig) -> Value {
    let mut transcription = json!({ "model": cfg.model });
    if !cfg.languages.is_empty() {
        transcription["languages"] = json!(cfg.languages);
    }
    json!({
        "type": "session.update",
        "session": {
            "type": "transcription",
            "audio": {
                "input": {
                    "format": { "type": "audio/pcm", "rate": SAMPLE_RATE },
                    "transcription": transcription,
                    "turn_detection": null
                }
            }
        }
    })
}

pub fn append_message(pcm16: &[i16]) -> Value {
    let bytes: Vec<u8> = pcm16.iter().flat_map(|s| s.to_le_bytes()).collect();
    json!({
        "type": "input_audio_buffer.append",
        "audio": base64::engine::general_purpose::STANDARD.encode(bytes)
    })
}

pub fn commit_message() -> Value {
    json!({ "type": "input_audio_buffer.commit" })
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServerEvent {
    SessionCreated,
    SessionUpdated,
    Committed { item_id: String },
    Delta { item_id: String, delta: String },
    Completed { item_id: String, transcript: String },
    Failed { item_id: String, message: String },
    Error { message: String },
    Other(String),
}

pub fn parse_server_event(text: &str) -> Option<ServerEvent> {
    let v: Value = serde_json::from_str(text).ok()?;
    let ty = v.get("type")?.as_str()?;
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let err_msg = |v: &Value| {
        v.get("error")
            .and_then(|e| e.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("error sin mensaje")
            .to_string()
    };
    Some(match ty {
        "session.created" => ServerEvent::SessionCreated,
        "session.updated" => ServerEvent::SessionUpdated,
        "input_audio_buffer.committed" => ServerEvent::Committed {
            item_id: s("item_id"),
        },
        "conversation.item.input_audio_transcription.delta" => ServerEvent::Delta {
            item_id: s("item_id"),
            delta: s("delta"),
        },
        "conversation.item.input_audio_transcription.completed" => ServerEvent::Completed {
            item_id: s("item_id"),
            transcript: s("transcript"),
        },
        "conversation.item.input_audio_transcription.failed" => ServerEvent::Failed {
            item_id: s("item_id"),
            message: err_msg(&v),
        },
        "error" => ServerEvent::Error {
            message: err_msg(&v),
        },
        other => ServerEvent::Other(other.to_string()),
    })
}

/// Convierte eventos del servidor en eventos de transcripción, acumulando parciales
/// por `item_id` y midiendo la latencia commit → texto final.
#[derive(Default)]
pub struct EventMapper {
    partials: HashMap<String, String>,
    pending_commits: VecDeque<Instant>,
    commit_times: HashMap<String, Instant>,
}

impl EventMapper {
    pub fn on_commit_sent(&mut self, at: Instant) {
        self.pending_commits.push_back(at);
    }

    pub fn map(&mut self, ev: ServerEvent, now: Instant) -> Option<TranscriptEvent> {
        match ev {
            ServerEvent::Committed { item_id } => {
                if let Some(t) = self.pending_commits.pop_front() {
                    self.commit_times.insert(item_id, t);
                }
                None
            }
            ServerEvent::Delta { item_id, delta } => {
                let text = self.partials.entry(item_id.clone()).or_default();
                text.push_str(&delta);
                Some(TranscriptEvent::Partial {
                    segment_id: item_id,
                    text: text.clone(),
                })
            }
            ServerEvent::Completed {
                item_id,
                transcript,
            } => {
                self.partials.remove(&item_id);
                let latency_ms = self
                    .commit_times
                    .remove(&item_id)
                    .map(|t| now.saturating_duration_since(t).as_millis() as u64);
                Some(TranscriptEvent::Final {
                    segment_id: item_id,
                    text: transcript,
                    latency_ms,
                })
            }
            ServerEvent::Failed { item_id, message } => {
                self.partials.remove(&item_id);
                self.commit_times.remove(&item_id);
                Some(TranscriptEvent::Error {
                    message: format!("transcripción fallida ({item_id}): {message}"),
                })
            }
            ServerEvent::Error { message } => Some(TranscriptEvent::Error { message }),
            ServerEvent::SessionCreated | ServerEvent::SessionUpdated | ServerEvent::Other(_) => {
                None
            }
        }
    }
}

// ---------- Conexión ----------

enum Outgoing {
    Append(Vec<i16>),
    Commit,
    Close,
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect(api_key: &str) -> Result<Socket> {
    let mut req = REALTIME_URL.into_client_request()?;
    req.headers_mut().insert(
        "Authorization",
        format!("Bearer {api_key}")
            .parse()
            .context("cabecera inválida")?,
    );
    let tcp = TcpStream::connect(("api.openai.com", 443))
        .context("no se pudo conectar con api.openai.com")?;
    let (mut socket, _resp) = tungstenite::client_tls(req, tcp)
        .map_err(|e| anyhow!("handshake WebSocket fallido: {e}"))?;
    // Tras el handshake, lecturas con timeout corto para poder intercalar envíos en el mismo hilo.
    let timeout = Some(Duration::from_millis(30));
    match socket.get_mut() {
        MaybeTlsStream::NativeTls(s) => s.get_ref().set_read_timeout(timeout)?,
        MaybeTlsStream::Plain(s) => s.set_read_timeout(timeout)?,
        _ => {}
    }
    Ok(socket)
}

fn is_timeout(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

fn send_json(socket: &mut Socket, v: &Value) -> Result<()> {
    socket.send(Message::text(v.to_string()))?;
    Ok(())
}

/// Espera a `session.updated` (o un error) tras configurar la sesión.
fn wait_session_ready(socket: &mut Socket) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        match socket.read() {
            Ok(Message::Text(t)) => match parse_server_event(t.as_str()) {
                // `session.created` llega antes; la configuración aplicada se confirma con `session.updated`.
                Some(ServerEvent::SessionUpdated) => return Ok(()),
                Some(ServerEvent::Error { message }) => {
                    bail!("OpenAI rechazó la sesión: {message}")
                }
                _ => {}
            },
            Ok(Message::Close(f)) => bail!("OpenAI cerró la conexión: {f:?}"),
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {}
            Err(e) => return Err(e.into()),
        }
    }
    bail!("timeout esperando la confirmación de la sesión")
}

fn socket_thread(mut socket: Socket, rx: Receiver<Outgoing>, events: Sender<TranscriptEvent>) {
    let mut mapper = EventMapper::default();
    let report = |events: &Sender<TranscriptEvent>, message: String| {
        let _ = events.send(TranscriptEvent::Error { message });
    };
    loop {
        // 1) Enviar lo pendiente.
        loop {
            let msg = match rx.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => Outgoing::Close,
            };
            let res = match msg {
                Outgoing::Append(pcm) => send_json(&mut socket, &append_message(&pcm)),
                Outgoing::Commit => {
                    mapper.on_commit_sent(Instant::now());
                    send_json(&mut socket, &commit_message())
                }
                Outgoing::Close => {
                    // Dar margen a que lleguen los últimos finales.
                    drain_until(&mut socket, &mut mapper, &events, Duration::from_secs(3));
                    let _ = socket.close(None);
                    let _ = socket.flush();
                    return;
                }
            };
            if let Err(e) = res {
                report(&events, format!("error enviando a OpenAI: {e:#}"));
                return;
            }
        }
        // 2) Leer con timeout corto.
        match socket.read() {
            Ok(Message::Text(t)) => {
                if let Some(ev) =
                    parse_server_event(t.as_str()).and_then(|e| mapper.map(e, Instant::now()))
                {
                    let _ = events.send(ev);
                }
            }
            Ok(Message::Close(f)) => {
                report(&events, format!("OpenAI cerró la conexión: {f:?}"));
                return;
            }
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {}
            Err(e) => {
                report(&events, format!("error de conexión con OpenAI: {e}"));
                return;
            }
        }
    }
}

fn drain_until(
    socket: &mut Socket,
    mapper: &mut EventMapper,
    events: &Sender<TranscriptEvent>,
    max: Duration,
) {
    let end = Instant::now() + max;
    while Instant::now() < end
        && (!mapper.pending_commits.is_empty() || !mapper.commit_times.is_empty())
    {
        match socket.read() {
            Ok(Message::Text(t)) => {
                if let Some(ev) =
                    parse_server_event(t.as_str()).and_then(|e| mapper.map(e, Instant::now()))
                {
                    let _ = events.send(ev);
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {}
            Err(_) => return,
        }
    }
}

// ---------- Adaptador ----------

pub struct OpenAiTranscriber {
    tx: Option<Sender<Outgoing>>,
    events: Receiver<TranscriptEvent>,
    thread: Option<JoinHandle<()>>,
    resampler: Option<LinearResampler>,
    gate: TurnGate,
    scratch_f32: Vec<f32>,
    resampled: Vec<f32>,
}

impl OpenAiTranscriber {
    /// Conecta, configura la sesión y lanza el hilo de red. Bloquea hasta que la sesión está lista.
    pub fn connect(api_key: &str, cfg: &OpenAiConfig) -> Result<Self> {
        let mut socket = connect(api_key)?;
        send_json(&mut socket, &session_update(cfg))?;
        wait_session_ready(&mut socket)?;
        let (tx, rx) = mpsc::channel();
        let (ev_tx, ev_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("openai-realtime".into())
            .spawn(move || socket_thread(socket, rx, ev_tx))?;
        Ok(Self {
            tx: Some(tx),
            events: ev_rx,
            thread: Some(thread),
            resampler: None,
            gate: TurnGate::new(TurnConfig::default()),
            scratch_f32: Vec::new(),
            resampled: Vec::new(),
        })
    }

    fn send(&self, msg: Outgoing) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(msg);
        }
    }
}

impl Transcriber for OpenAiTranscriber {
    fn send_audio(&mut self, pcm16: &[i16], sample_rate: u32) {
        if pcm16.is_empty() {
            return;
        }
        if self.resampler.as_ref().map(|r| r.in_rate()) != Some(sample_rate) {
            self.resampler = Some(LinearResampler::new(sample_rate, SAMPLE_RATE));
        }
        self.scratch_f32.clear();
        self.scratch_f32
            .extend(pcm16.iter().map(|&s| s as f32 / i16::MAX as f32));
        self.resampled.clear();
        if let Some(r) = self.resampler.as_mut() {
            r.process(&self.scratch_f32, &mut self.resampled);
        }
        let pcm24 = crate::pcm::f32_to_i16(&self.resampled);
        for action in self.gate.push(&pcm24) {
            match action {
                GateAction::Append(chunk) => self.send(Outgoing::Append(chunk)),
                GateAction::Commit => self.send(Outgoing::Commit),
            }
        }
    }

    fn poll_events(&mut self) -> Vec<TranscriptEvent> {
        self.events.try_iter().collect()
    }

    fn finish(&mut self) {
        if let Some(GateAction::Commit) = self.gate.flush() {
            self.send(Outgoing::Commit);
        }
    }
}

impl Drop for OpenAiTranscriber {
    fn drop(&mut self) {
        if let Some(GateAction::Commit) = self.gate.flush() {
            self.send(Outgoing::Commit);
        }
        self.send(Outgoing::Close);
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_update_shape() {
        let v = session_update(&OpenAiConfig::default());
        assert_eq!(v["type"], "session.update");
        assert_eq!(v["session"]["type"], "transcription");
        let input = &v["session"]["audio"]["input"];
        assert_eq!(input["format"]["type"], "audio/pcm");
        assert_eq!(input["format"]["rate"], 24_000);
        assert_eq!(input["transcription"]["model"], "gpt-live-transcribe");
        assert_eq!(input["transcription"]["languages"], json!(["es"]));
        assert!(input["transcription"].get("language").is_none());
        assert!(input["turn_detection"].is_null());
    }

    #[test]
    fn no_languages_field_when_empty() {
        let cfg = OpenAiConfig {
            languages: vec![],
            ..Default::default()
        };
        let v = session_update(&cfg);
        assert!(
            v["session"]["audio"]["input"]["transcription"]
                .get("languages")
                .is_none()
        );
    }

    #[test]
    fn append_is_base64_pcm16_le() {
        let v = append_message(&[1, -2]);
        assert_eq!(v["type"], "input_audio_buffer.append");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(v["audio"].as_str().unwrap())
            .unwrap();
        assert_eq!(bytes, vec![1, 0, 0xFE, 0xFF]);
    }

    #[test]
    fn parses_server_events() {
        assert_eq!(
            parse_server_event(
                r#"{"type":"conversation.item.input_audio_transcription.delta","item_id":"item_1","content_index":0,"delta":"Hola"}"#
            ),
            Some(ServerEvent::Delta {
                item_id: "item_1".into(),
                delta: "Hola".into()
            })
        );
        assert_eq!(
            parse_server_event(
                r#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"item_1","content_index":0,"transcript":"Hola, ¿qué tal?"}"#
            ),
            Some(ServerEvent::Completed {
                item_id: "item_1".into(),
                transcript: "Hola, ¿qué tal?".into()
            })
        );
        assert_eq!(
            parse_server_event(
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"bad"}}"#
            ),
            Some(ServerEvent::Error {
                message: "bad".into()
            })
        );
        assert_eq!(
            parse_server_event(
                r#"{"type":"input_audio_buffer.committed","item_id":"item_2","previous_item_id":null}"#
            ),
            Some(ServerEvent::Committed {
                item_id: "item_2".into()
            })
        );
        assert_eq!(
            parse_server_event(r#"{"type":"session.updated"}"#),
            Some(ServerEvent::SessionUpdated)
        );
        assert_eq!(parse_server_event("no json"), None);
    }

    #[test]
    fn mapper_accumulates_partials_and_measures_latency() {
        let mut m = EventMapper::default();
        let t0 = Instant::now();
        m.on_commit_sent(t0);
        assert_eq!(
            m.map(
                ServerEvent::Committed {
                    item_id: "a".into()
                },
                t0
            ),
            None
        );
        m.map(
            ServerEvent::Delta {
                item_id: "a".into(),
                delta: "Hola ".into(),
            },
            t0,
        );
        let p = m.map(
            ServerEvent::Delta {
                item_id: "a".into(),
                delta: "mundo".into(),
            },
            t0,
        );
        assert_eq!(
            p,
            Some(TranscriptEvent::Partial {
                segment_id: "a".into(),
                text: "Hola mundo".into()
            })
        );
        let f = m.map(
            ServerEvent::Completed {
                item_id: "a".into(),
                transcript: "Hola mundo.".into(),
            },
            t0 + Duration::from_millis(850),
        );
        assert_eq!(
            f,
            Some(TranscriptEvent::Final {
                segment_id: "a".into(),
                text: "Hola mundo.".into(),
                latency_ms: Some(850)
            })
        );
    }

    #[test]
    fn mapper_handles_out_of_order_finals() {
        let mut m = EventMapper::default();
        let t0 = Instant::now();
        m.on_commit_sent(t0);
        m.on_commit_sent(t0 + Duration::from_millis(100));
        m.map(
            ServerEvent::Committed {
                item_id: "a".into(),
            },
            t0,
        );
        m.map(
            ServerEvent::Committed {
                item_id: "b".into(),
            },
            t0,
        );
        let fb = m.map(
            ServerEvent::Completed {
                item_id: "b".into(),
                transcript: "B".into(),
            },
            t0 + Duration::from_millis(600),
        );
        let fa = m.map(
            ServerEvent::Completed {
                item_id: "a".into(),
                transcript: "A".into(),
            },
            t0 + Duration::from_millis(700),
        );
        assert!(matches!(
            fb,
            Some(TranscriptEvent::Final {
                latency_ms: Some(500),
                ..
            })
        ));
        assert!(matches!(
            fa,
            Some(TranscriptEvent::Final {
                latency_ms: Some(700),
                ..
            })
        ));
    }
}
