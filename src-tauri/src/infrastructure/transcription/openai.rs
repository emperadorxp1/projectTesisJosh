//! Transcripción en tiempo real con OpenAI (WebSocket), portada del spike.
//!
//! Protocolo verificado en la documentación oficial el 2026-12-02 (D-008):
//! - `wss://api.openai.com/v1/realtime?intent=transcription`, cabecera `Authorization: Bearer`.
//! - `session.update` con `session.type = "transcription"`, audio `audio/pcm` a 24 kHz
//!   (PCM16 mono LE en base64), `transcription.model = "gpt-live-transcribe"`, `languages`
//!   (array ISO 639-1) y `turn_detection: null` (turnos marcados por el cliente).
//! - `input_audio_buffer.append` / `input_audio_buffer.commit`.
//! - Eventos `input_audio_buffer.committed`,
//!   `conversation.item.input_audio_transcription.delta` / `.completed` / `.failed` y `error`.
//!
//! El socket vive en un hilo propio que intercala envíos y lecturas con timeout corto.
//! La cola de envío es acotada: si se llena (red lenta), el audio se descarta y se cuenta.

use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::domain::ports::{ConnectError, RealtimeTranscriber, StreamEvent, TranscriptionStream};
use crate::logging::redact;

pub const REALTIME_URL: &str = "wss://api.openai.com/v1/realtime?intent=transcription";
const HOST: &str = "api.openai.com";
pub const SAMPLE_RATE: u32 = 24_000;
pub const DEFAULT_MODEL: &str = "gpt-live-transcribe";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const SESSION_TIMEOUT: Duration = Duration::from_secs(8);
const READ_TIMEOUT: Duration = Duration::from_millis(20);
/// Mensajes en cola de envío (lotes de ~100 ms: unos 25 s de margen).
const OUTGOING_CAPACITY: usize = 256;

// ---------- Mensajes (funciones puras) ----------

pub fn session_update(model: &str, languages: &[String]) -> Value {
    let mut transcription = json!({ "model": model });
    if !languages.is_empty() {
        transcription["languages"] = json!(languages);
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
    SessionUpdated,
    Stream(StreamEvent),
    /// Error con su `code` (p. ej. `invalid_api_key`).
    Error {
        code: Option<String>,
        message: String,
    },
    Other,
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
    let err = v.get("error");
    let err_msg = || {
        redact(
            err.and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("error sin mensaje"),
        )
    };
    Some(match ty {
        "session.updated" => ServerEvent::SessionUpdated,
        "input_audio_buffer.committed" => ServerEvent::Stream(StreamEvent::Committed {
            item_id: s("item_id"),
        }),
        "conversation.item.input_audio_transcription.delta" => {
            ServerEvent::Stream(StreamEvent::Delta {
                item_id: s("item_id"),
                delta: s("delta"),
            })
        }
        "conversation.item.input_audio_transcription.completed" => {
            ServerEvent::Stream(StreamEvent::Completed {
                item_id: s("item_id"),
                transcript: s("transcript"),
            })
        }
        "conversation.item.input_audio_transcription.failed" => {
            ServerEvent::Stream(StreamEvent::Failed {
                item_id: s("item_id"),
                message: err_msg(),
            })
        }
        "error" => ServerEvent::Error {
            code: err
                .and_then(|e| e.get("code"))
                .and_then(Value::as_str)
                .map(String::from),
            message: err_msg(),
        },
        _ => ServerEvent::Other,
    })
}

/// Errores de autenticación o permisos: reintentar no sirve.
fn is_auth_code(code: Option<&str>, message: &str) -> bool {
    matches!(
        code,
        Some("invalid_api_key" | "insufficient_quota" | "model_not_found")
    ) || message.to_lowercase().contains("api key")
}

fn auth_error() -> ConnectError {
    ConnectError {
        message: "OpenAI rechazó la clave. Revísala en Ajustes.".into(),
        retryable: false,
    }
}

fn retryable(message: impl Into<String>) -> ConnectError {
    ConnectError {
        message: message.into(),
        retryable: true,
    }
}

// ---------- Conexión ----------

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn set_read_timeout(socket: &mut Socket, t: Duration) {
    let _ = match socket.get_mut() {
        MaybeTlsStream::NativeTls(s) => s.get_ref().set_read_timeout(Some(t)),
        MaybeTlsStream::Plain(s) => s.set_read_timeout(Some(t)),
        _ => Ok(()),
    };
}

fn is_timeout(e: &tungstenite::Error) -> bool {
    matches!(e, tungstenite::Error::Io(io) if matches!(io.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

fn open_socket(api_key: &str) -> Result<Socket, ConnectError> {
    let mut req = REALTIME_URL
        .into_client_request()
        .map_err(|e| retryable(format!("petición inválida: {e}")))?;
    let auth = format!("Bearer {api_key}")
        .parse()
        .map_err(|_| auth_error())?;
    req.headers_mut().insert("Authorization", auth);

    let addrs: Vec<_> = (HOST, 443)
        .to_socket_addrs()
        .map_err(|_| retryable("sin conexión a internet (no se resuelve api.openai.com)"))?
        .collect();
    let tcp = addrs
        .iter()
        .find_map(|a| TcpStream::connect_timeout(a, CONNECT_TIMEOUT).ok())
        .ok_or_else(|| retryable("no se pudo conectar con api.openai.com"))?;
    // Timeouts también durante el handshake TLS/WebSocket, para no colgarse.
    let _ = tcp.set_read_timeout(Some(SESSION_TIMEOUT));
    let _ = tcp.set_write_timeout(Some(SESSION_TIMEOUT));
    let _ = tcp.set_nodelay(true);
    match tungstenite::client_tls(req, tcp) {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(resp))) => {
            let code = resp.status().as_u16();
            if matches!(code, 401 | 403) {
                Err(auth_error())
            } else {
                Err(retryable(format!("OpenAI respondió HTTP {code}")))
            }
        }
        Err(e) => Err(retryable(format!(
            "falló el handshake con OpenAI: {}",
            redact(&e.to_string())
        ))),
    }
}

fn send_json(socket: &mut Socket, v: &Value) -> Result<(), tungstenite::Error> {
    socket.send(Message::text(v.to_string()))
}

/// Espera a `session.updated` (o un error) tras configurar la sesión.
fn wait_session_ready(socket: &mut Socket) -> Result<(), ConnectError> {
    set_read_timeout(socket, Duration::from_millis(200));
    let deadline = Instant::now() + SESSION_TIMEOUT;
    while Instant::now() < deadline {
        match socket.read() {
            Ok(Message::Text(t)) => match parse_server_event(t.as_str()) {
                Some(ServerEvent::SessionUpdated) => return Ok(()),
                Some(ServerEvent::Error { code, message }) => {
                    return Err(if is_auth_code(code.as_deref(), &message) {
                        auth_error()
                    } else {
                        ConnectError {
                            message: format!("OpenAI rechazó la sesión: {message}"),
                            // Un error de configuración no se arregla reintentando.
                            retryable: false,
                        }
                    });
                }
                _ => {}
            },
            Ok(Message::Close(_)) => return Err(retryable("OpenAI cerró la conexión")),
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {}
            Err(e) => {
                return Err(retryable(format!(
                    "conexión perdida al configurar la sesión: {}",
                    redact(&e.to_string())
                )));
            }
        }
    }
    Err(retryable("OpenAI no confirmó la sesión a tiempo"))
}

enum Outgoing {
    Append(Vec<i16>),
    Commit,
}

fn socket_thread(
    mut socket: Socket,
    rx: Receiver<Outgoing>,
    events: Sender<StreamEvent>,
    stop: Arc<AtomicBool>,
) {
    set_read_timeout(&mut socket, READ_TIMEOUT);
    let reason = loop {
        if stop.load(Ordering::Relaxed) {
            let _ = socket.close(None);
            let _ = socket.flush();
            return;
        }
        // 1) Enviar lo pendiente.
        let mut send_err = None;
        loop {
            let msg = match rx.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    stop.store(true, Ordering::Relaxed);
                    break;
                }
            };
            let v = match msg {
                Outgoing::Append(pcm) => append_message(&pcm),
                Outgoing::Commit => commit_message(),
            };
            if let Err(e) = send_json(&mut socket, &v) {
                send_err = Some(format!(
                    "error enviando a OpenAI: {}",
                    redact(&e.to_string())
                ));
                break;
            }
        }
        if let Some(r) = send_err {
            break r;
        }
        // 2) Leer con timeout corto.
        match socket.read() {
            Ok(Message::Text(t)) => match parse_server_event(t.as_str()) {
                Some(ServerEvent::Stream(ev)) => {
                    let _ = events.send(ev);
                }
                Some(ServerEvent::Error { code, message }) => {
                    if is_auth_code(code.as_deref(), &message) {
                        break "OpenAI rechazó la clave".into();
                    }
                    let _ = events.send(StreamEvent::Error { message });
                }
                _ => {}
            },
            Ok(Message::Close(_)) => break "OpenAI cerró la conexión".into(),
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {}
            Err(e) => break format!("conexión con OpenAI perdida: {}", redact(&e.to_string())),
        }
    };
    let _ = events.send(StreamEvent::Closed { reason });
}

// ---------- Adaptador ----------

/// Conecta con la clave guardada en el almacén del sistema (nunca llega al frontend).
pub struct OpenAiTranscriber {
    api_key: String,
    model: String,
}

impl OpenAiTranscriber {
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            model: DEFAULT_MODEL.into(),
        }
    }
}

impl RealtimeTranscriber for OpenAiTranscriber {
    fn connect(&self, languages: &[String]) -> Result<Box<dyn TranscriptionStream>, ConnectError> {
        let mut socket = open_socket(&self.api_key)?;
        send_json(&mut socket, &session_update(&self.model, languages)).map_err(|e| {
            retryable(format!(
                "error configurando la sesión: {}",
                redact(&e.to_string())
            ))
        })?;
        wait_session_ready(&mut socket)?;
        let (tx, rx) = mpsc::sync_channel(OUTGOING_CAPACITY);
        let (ev_tx, ev_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = stop.clone();
        let thread = std::thread::Builder::new()
            .name("openai-realtime".into())
            .spawn(move || socket_thread(socket, rx, ev_tx, stop_t))
            .map_err(|e| retryable(format!("no se pudo lanzar el hilo de red: {e}")))?;
        Ok(Box::new(OpenAiStream {
            tx: Some(tx),
            events: ev_rx,
            stop,
            thread: Some(thread),
            dropped: AtomicU64::new(0),
        }))
    }
}

struct OpenAiStream {
    tx: Option<SyncSender<Outgoing>>,
    events: Receiver<StreamEvent>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Lotes de audio descartados por cola de envío llena.
    dropped: AtomicU64,
}

impl OpenAiStream {
    fn send(&self, msg: Outgoing) -> bool {
        match self.tx.as_ref().map(|tx| tx.try_send(msg)) {
            Some(Ok(())) => true,
            Some(Err(TrySendError::Full(_))) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                true
            }
            _ => false,
        }
    }
}

impl TranscriptionStream for OpenAiStream {
    fn append(&mut self, pcm16: &[i16]) -> bool {
        self.send(Outgoing::Append(pcm16.to_vec()))
    }

    fn commit(&mut self) -> bool {
        self.send(Outgoing::Commit)
    }

    fn poll(&mut self) -> Vec<StreamEvent> {
        self.events.try_iter().collect()
    }
}

impl Drop for OpenAiStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.tx.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let dropped = self.dropped.load(Ordering::Relaxed);
        if dropped > 0 {
            tracing::warn!(dropped, "lotes de audio descartados por red lenta");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_update_shape() {
        let v = session_update(DEFAULT_MODEL, &["es".into(), "en".into()]);
        assert_eq!(v["type"], "session.update");
        assert_eq!(v["session"]["type"], "transcription");
        let input = &v["session"]["audio"]["input"];
        assert_eq!(input["format"]["type"], "audio/pcm");
        assert_eq!(input["format"]["rate"], 24_000);
        assert_eq!(input["transcription"]["model"], "gpt-live-transcribe");
        assert_eq!(input["transcription"]["languages"], json!(["es", "en"]));
        assert!(input["transcription"].get("language").is_none());
        assert!(input["turn_detection"].is_null());
        let none = session_update(DEFAULT_MODEL, &[]);
        assert!(
            none["session"]["audio"]["input"]["transcription"]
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
        assert_eq!(
            commit_message(),
            json!({ "type": "input_audio_buffer.commit" })
        );
    }

    #[test]
    fn parses_server_events() {
        assert_eq!(
            parse_server_event(
                r#"{"type":"conversation.item.input_audio_transcription.delta","item_id":"item_1","content_index":0,"delta":"Hola"}"#
            ),
            Some(ServerEvent::Stream(StreamEvent::Delta {
                item_id: "item_1".into(),
                delta: "Hola".into()
            }))
        );
        assert_eq!(
            parse_server_event(
                r#"{"type":"conversation.item.input_audio_transcription.completed","item_id":"item_1","content_index":0,"transcript":"Hola, ¿qué tal?"}"#
            ),
            Some(ServerEvent::Stream(StreamEvent::Completed {
                item_id: "item_1".into(),
                transcript: "Hola, ¿qué tal?".into()
            }))
        );
        assert_eq!(
            parse_server_event(
                r#"{"type":"input_audio_buffer.committed","item_id":"item_2","previous_item_id":null}"#
            ),
            Some(ServerEvent::Stream(StreamEvent::Committed {
                item_id: "item_2".into()
            }))
        );
        assert_eq!(
            parse_server_event(
                r#"{"type":"conversation.item.input_audio_transcription.failed","item_id":"item_3","error":{"message":"audio ilegible"}}"#
            ),
            Some(ServerEvent::Stream(StreamEvent::Failed {
                item_id: "item_3".into(),
                message: "audio ilegible".into()
            }))
        );
        assert_eq!(
            parse_server_event(r#"{"type":"session.updated"}"#),
            Some(ServerEvent::SessionUpdated)
        );
        assert_eq!(
            parse_server_event(r#"{"type":"session.created"}"#),
            Some(ServerEvent::Other)
        );
        assert_eq!(parse_server_event("no json"), None);
    }

    #[test]
    fn error_events_keep_code_and_hide_keys() {
        let ev = parse_server_event(
            r#"{"type":"error","error":{"type":"invalid_request_error","code":"invalid_api_key","message":"Incorrect API key provided: sk-proj-abcdefghijklmnopqrstuv"}}"#,
        );
        let Some(ServerEvent::Error { code, message }) = ev else {
            panic!("se esperaba error")
        };
        assert_eq!(code.as_deref(), Some("invalid_api_key"));
        assert!(
            !message.contains("abcdefghijklmnop"),
            "la clave no debe aparecer"
        );
        assert!(is_auth_code(code.as_deref(), &message));
        assert!(!is_auth_code(
            Some("input_audio_buffer_commit_empty"),
            "buffer too small"
        ));
    }
}
