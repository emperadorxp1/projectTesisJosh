use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use clap::{Parser, Subcommand, ValueEnum};

use audio_spike::pipeline::{SourceMonitor, Summary, bar};
use audio_spike::queue::sample_queue;
use audio_spike::synthetic;
use audio_spike::transcriber::{MockTranscriber, Transcriber, TranscriptEvent};

/// Capacidad de cada cola: 2 s de audio a 48 kHz estéreo.
const QUEUE_CAPACITY: usize = 48_000 * 2 * 2;
const TICK: Duration = Duration::from_millis(250);

#[derive(Parser)]
#[command(
    about = "Spike fase 0: captura WASAPI loopback + micrófono cpal, nivel RMS y transcriptor simulado"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Lista dispositivos de audio (WASAPI y cpal).
    Devices,
    /// Captura audio real durante unos segundos y muestra niveles.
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
        /// Pasar el audio por el transcriptor simulado.
        #[arg(long)]
        mock_transcribe: bool,
        /// Confirma que tienes permiso para capturar este audio. Obligatorio.
        #[arg(long)]
        consent: bool,
    },
    /// Prueba el flujo completo con un tono sintético, sin hardware.
    Synthetic {
        #[arg(long, default_value_t = 5)]
        secs: u64,
    },
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Source {
    Loopback,
    Mic,
    Both,
}

fn mock() -> Option<Box<dyn Transcriber>> {
    Some(Box::new(MockTranscriber::new(0.02, 400)))
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Devices => devices(),
        Cmd::Synthetic { secs } => run_synthetic(secs),
        Cmd::Capture {
            source,
            pid,
            render_index,
            mic_index,
            secs,
            mock_transcribe,
            consent,
        } => {
            if !consent {
                bail!(
                    "la captura requiere --consent: confirma que tienes permiso para capturar este audio"
                );
            }
            run_capture(source, pid, render_index, mic_index, secs, mock_transcribe)
        }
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
    let mut monitors = vec![SourceMonitor::new("synthetic", format, c, mock())];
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
    mock_transcribe: bool,
) -> Result<()> {
    use audio_spike::capture_cpal::start_mic;
    use audio_spike::capture_wasapi::{LoopbackTarget, start_loopback};

    println!("● CAPTURANDO AUDIO durante {secs} s — no se guarda audio en disco.");
    if source != Source::Mic && pid.is_none() {
        println!(
            "  Aviso: el loopback del dispositivo incluye notificaciones y cualquier otra aplicación."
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
        let (p, c) = sample_queue(QUEUE_CAPACITY);
        let cap = start_loopback(target, p)?;
        monitors.push(SourceMonitor::new(
            "remote_audio",
            cap.format.clone(),
            c,
            mock_transcribe.then(mock).flatten(),
        ));
        loopback = Some(cap);
    }
    if source != Source::Loopback {
        let (p, c) = sample_queue(QUEUE_CAPACITY);
        let (stream, format) = start_mic(mic_index, p)?;
        monitors.push(SourceMonitor::new(
            "local_mic",
            format,
            c,
            mock_transcribe.then(mock).flatten(),
        ));
        mic_stream = Some(stream);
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
    _: bool,
) -> Result<()> {
    bail!("solo disponible en Windows")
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
                match e {
                    TranscriptEvent::Partial { segment_id, text } => {
                        println!("    [{}] parcial #{segment_id}: {text}", m.name)
                    }
                    TranscriptEvent::Final { segment_id, text } => {
                        println!("    [{}] final   #{segment_id}: {text}", m.name)
                    }
                }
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
