use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};

use audio_spike::openai::{OpenAiConfig, OpenAiTranscriber};
use audio_spike::pipeline::{SourceMonitor, Summary, bar};
use audio_spike::queue::sample_queue;
use audio_spike::transcriber::{MockTranscriber, Transcriber, TranscriptEvent};
use audio_spike::{secrets, synthetic};

/// Capacidad de cada cola: 2 s de audio a 48 kHz estéreo.
const QUEUE_CAPACITY: usize = 48_000 * 2 * 2;
const TICK: Duration = Duration::from_millis(250);
/// Tiempo de espera de los últimos textos finales tras parar la captura.
const FINAL_DRAIN: Duration = Duration::from_secs(4);

#[derive(Parser)]
#[command(
    about = "Spike fase 0: captura WASAPI loopback + micrófono cpal, nivel RMS y transcripción"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lista dispositivos de audio (WASAPI y cpal).
    Devices,
    /// Captura audio real durante unos segundos, muestra niveles y, opcionalmente, transcribe.
    Capture {
        /// Fuentes a capturar.
        #[arg(long, value_enum, default_value_t = Source::Both)]
        source: Source,
        /// Capturar solo el audio de este proceso (p. ej. el PID de Zoom) en lugar del dispositivo completo.
        #[arg(long)]
        pid: Option<u32>,
        /// Índice del dispositivo de salida WASAPI (por defecto, el predeterminado).
        #[arg(long)]
        render_index: Option<u32>,
        /// Índice del micrófono en cpal (por defecto, el predeterminado).
        #[arg(long)]
        mic_index: Option<usize>,
        /// Duración en segundos.
        #[arg(long, default_value_t = 10)]
        secs: u64,
        /// Transcripción: ninguna, simulada u OpenAI (requiere `key set`; tiene coste).
        #[arg(long, value_enum, default_value_t = TranscribeMode::None)]
        transcribe: TranscribeMode,
        /// Idiomas para OpenAI, separados por comas (ISO 639-1).
        #[arg(long, default_value = "es", value_delimiter = ',')]
        languages: Vec<String>,
        /// Confirma que tienes permiso para capturar este audio. Obligatorio.
        #[arg(long)]
        consent: bool,
    },
    /// Prueba el flujo completo con un tono sintético, sin hardware.
    Synthetic {
        #[arg(long, default_value_t = 5)]
        secs: u64,
    },
    /// Gestiona la API key de OpenAI en el Administrador de credenciales de Windows.
    Key {
        #[command(subcommand)]
        action: KeyAction,
    },
}

#[derive(Subcommand)]
enum KeyAction {
    /// Pide la clave (sin mostrarla) y la guarda.
    Set,
    /// Indica si hay una clave guardada (sin mostrarla).
    Status,
    /// Borra la clave guardada.
    Delete,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Source {
    Loopback,
    Mic,
    Both,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum TranscribeMode {
    None,
    Mock,
    Openai,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Devices => devices(),
        Cmd::Synthetic { secs } => run_synthetic(secs),
        Cmd::Key { action } => key(action),
        Cmd::Capture {
            source,
            pid,
            render_index,
            mic_index,
            secs,
            transcribe,
            languages,
            consent,
        } => {
            if !consent {
                bail!(
                    "la captura requiere --consent: confirma que tienes permiso para capturar este audio"
                );
            }
            let factory = TranscriberFactory::new(transcribe, languages)?;
            run_capture(source, pid, render_index, mic_index, secs, &factory)
        }
    }
}

fn key(action: KeyAction) -> Result<()> {
    match action {
        KeyAction::Set => {
            let key = rpassword::prompt_password(
                "Pega tu API key de OpenAI (no se mostrará) y pulsa Enter: ",
            )?;
            let key = key.trim();
            if !secrets::looks_like_openai_key(key) {
                bail!(
                    "eso no parece una API key de OpenAI (debe empezar por \"sk-\"); no se ha guardado nada"
                );
            }
            secrets::set_openai_key(key)?;
            println!(
                "Clave guardada en el Administrador de credenciales de Windows (meeting-copilot / openai-api-key)."
            );
        }
        KeyAction::Status => match secrets::get_openai_key()? {
            Some(k) => println!("Hay una clave guardada ({} caracteres).", k.len()),
            None => println!("No hay ninguna clave guardada. Usa: cargo run -- key set"),
        },
        KeyAction::Delete => {
            if secrets::delete_openai_key()? {
                println!("Clave borrada.");
            } else {
                println!("No había ninguna clave guardada.");
            }
        }
    }
    Ok(())
}

/// Crea un transcriptor por fuente según el modo elegido.
struct TranscriberFactory {
    mode: TranscribeMode,
    cfg: OpenAiConfig,
    api_key: Option<String>,
}

impl TranscriberFactory {
    fn new(mode: TranscribeMode, languages: Vec<String>) -> Result<Self> {
        let api_key = if mode == TranscribeMode::Openai {
            Some(secrets::get_openai_key()?.context(
                "no hay API key de OpenAI guardada. Ejecuta primero: cargo run -- key set",
            )?)
        } else {
            None
        };
        let languages = languages
            .into_iter()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        Ok(Self {
            mode,
            cfg: OpenAiConfig {
                languages,
                ..Default::default()
            },
            api_key,
        })
    }

    fn make(&self, source: &str) -> Result<Option<Box<dyn Transcriber>>> {
        Ok(match self.mode {
            TranscribeMode::None => None,
            TranscribeMode::Mock => Some(Box::new(MockTranscriber::new(0.02, 400))),
            TranscribeMode::Openai => {
                let key = self.api_key.as_deref().unwrap_or_default();
                println!("  Conectando {source} con OpenAI ({})…", self.cfg.model);
                Some(Box::new(OpenAiTranscriber::connect(key, &self.cfg)?))
            }
        })
    }
}

#[cfg(windows)]
fn devices() -> Result<()> {
    audio_spike::capture_wasapi::print_devices()?;
    println!();
    audio_spike::capture_cpal::print_devices()
}

#[cfg(not(windows))]
fn devices() -> Result<()> {
    bail!("solo disponible en Windows")
}

fn run_synthetic(secs: u64) -> Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let (p, c) = sample_queue(QUEUE_CAPACITY);
    let (handle, format) = synthetic::start_tone(48_000, 2, 0.5, p, stop.clone());
    let mock: Box<dyn Transcriber> = Box::new(MockTranscriber::new(0.02, 400));
    let mut monitors = vec![SourceMonitor::new("synthetic", format, c, Some(mock))];
    let summaries = monitor_loop(&mut monitors, secs);
    stop.store(true, Ordering::Relaxed);
    let _ = handle.join();
    print_summaries(&summaries);
    Ok(())
}

#[cfg(windows)]
fn run_capture(
    source: Source,
    pid: Option<u32>,
    render_index: Option<u32>,
    mic_index: Option<usize>,
    secs: u64,
    factory: &TranscriberFactory,
) -> Result<()> {
    use audio_spike::capture_cpal::start_mic;
    use audio_spike::capture_wasapi::{LoopbackTarget, start_loopback};

    if factory.mode == TranscribeMode::Openai {
        println!(
            "  Aviso: la transcripción con OpenAI envía el audio con voz a sus servidores y tiene coste por minuto."
        );
    }

    let mut monitors = Vec::new();
    let mut loopback = None;
    let mut mic_stream = None;

    if source != Source::Mic {
        let target = match (pid, render_index) {
            (Some(pid), _) => LoopbackTarget::Process { pid },
            (None, Some(i)) => LoopbackTarget::RenderIndex(i),
            (None, None) => LoopbackTarget::DefaultRender,
        };
        let transcriber = factory.make("remote_audio")?;
        let (p, c) = sample_queue(QUEUE_CAPACITY);
        let cap = start_loopback(target, p)?;
        monitors.push(SourceMonitor::new(
            "remote_audio",
            cap.format.clone(),
            c,
            transcriber,
        ));
        loopback = Some(cap);
    }
    if source != Source::Loopback {
        let transcriber = factory.make("local_mic")?;
        let (p, c) = sample_queue(QUEUE_CAPACITY);
        let (stream, format) = start_mic(mic_index, p)?;
        monitors.push(SourceMonitor::new("local_mic", format, c, transcriber));
        mic_stream = Some(stream);
    }

    println!("● CAPTURANDO AUDIO durante {secs} s — no se guarda audio en disco.");
    if source != Source::Mic && pid.is_none() {
        println!(
            "  Aviso: el loopback del dispositivo incluye notificaciones y cualquier otra aplicación."
        );
    }
    for m in &monitors {
        println!("  {}: {}", m.name, m.format.description);
    }

    let summaries = monitor_loop(&mut monitors, secs);

    // Liberar dispositivos explícitamente.
    drop(mic_stream);
    if let Some(cap) = loopback {
        cap.stop()?;
    }
    println!("● Captura detenida y dispositivos liberados.");

    if factory.mode != TranscribeMode::None {
        for m in monitors.iter_mut() {
            m.finish();
        }
        let end = Instant::now() + FINAL_DRAIN;
        while Instant::now() < end {
            std::thread::sleep(TICK);
            for m in monitors.iter_mut() {
                let name = m.name;
                for e in m.poll_events() {
                    print_event(name, e);
                }
            }
        }
    }
    drop(monitors);
    print_summaries(&summaries);
    Ok(())
}

#[cfg(not(windows))]
fn run_capture(
    _: Source,
    _: Option<u32>,
    _: Option<u32>,
    _: Option<usize>,
    _: u64,
    _: &TranscriberFactory,
) -> Result<()> {
    bail!("solo disponible en Windows")
}

fn print_event(source: &str, e: TranscriptEvent) {
    match e {
        TranscriptEvent::Partial { segment_id, text } => {
            println!("    [{source}] parcial {segment_id}: {text}")
        }
        TranscriptEvent::Final {
            segment_id,
            text,
            latency_ms,
        } => {
            let lat = latency_ms
                .map(|l| format!(" ({l} ms tras fin de turno)"))
                .unwrap_or_default();
            println!("    [{source}] FINAL   {segment_id}: {text}{lat}")
        }
        TranscriptEvent::Error { message } => println!("    [{source}] ERROR: {message}"),
    }
}

fn monitor_loop(monitors: &mut [SourceMonitor], secs: u64) -> Vec<Summary> {
    let start = Instant::now();
    let end = start + Duration::from_secs(secs);
    let mut next = start + TICK;
    while Instant::now() < end {
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        next += TICK;
        let mut line = format!("{:6.2}s", start.elapsed().as_secs_f32());
        for m in monitors.iter_mut() {
            let t = m.tick();
            line.push_str(&format!(
                " | {:<12} {} {:7.1} dBFS (pico {:6.1})",
                m.name,
                bar(t.rms_dbfs, 20),
                t.rms_dbfs,
                t.peak_dbfs
            ));
            for e in t.events {
                print_event(m.name, e);
            }
        }
        println!("{line}");
    }
    let wall = start.elapsed();
    monitors.iter().map(|m| m.summary(wall)).collect()
}

fn print_summaries(summaries: &[Summary]) {
    println!("\nResumen:");
    for s in summaries {
        println!("  {} — {}", s.name, s.description);
        println!(
            "    muestras {} · audio {:.2} s / reloj {:.2} s · descartadas {} · discontinuidades {} · RMS máx {:.1} dBFS",
            s.samples, s.audio_secs, s.wall_secs, s.dropped, s.discontinuities, s.max_rms_dbfs
        );
    }
}
