//! Captura del audio del sistema mediante WASAPI loopback (crate `wasapi`).
//!
//! Los objetos COM se crean y usan dentro del hilo de captura. El hilo lee paquetes,
//! los convierte a f32 y los empuja a la cola acotada; no hace red ni disco.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

use anyhow::{Context, Result, anyhow};
use wasapi::{
    AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat, initialize_mta,
};

use crate::StreamFormat;
use crate::pcm::f32le_bytes_to_f32;
use crate::queue::SampleProducer;

/// Qué audio de salida capturar.
#[derive(Debug, Clone, Copy)]
pub enum LoopbackTarget {
    /// Dispositivo de salida predeterminado.
    DefaultRender,
    /// Dispositivo de salida por índice (ver `devices`).
    RenderIndex(u32),
    /// Solo el audio de un proceso y sus hijos (p. ej. Zoom).
    Process { pid: u32 },
}

pub struct LoopbackCapture {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<()>>>,
    pub format: StreamFormat,
}

impl LoopbackCapture {
    /// Detiene la captura, espera al hilo y devuelve su resultado.
    pub fn stop(mut self) -> Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        match self.thread.take() {
            Some(t) => t
                .join()
                .map_err(|_| anyhow!("el hilo de captura WASAPI entró en pánico"))?,
            None => Ok(()),
        }
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Lanza el hilo de captura y espera a que el cliente quede inicializado.
pub fn start_loopback(target: LoopbackTarget, producer: SampleProducer) -> Result<LoopbackCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let (init_tx, init_rx) = mpsc::channel::<Result<StreamFormat>>();
    let stop_t = stop.clone();
    let thread = std::thread::Builder::new()
        .name("wasapi-loopback".into())
        .spawn(move || capture_thread(target, producer, stop_t, init_tx))?;

    match init_rx.recv() {
        Ok(Ok(format)) => Ok(LoopbackCapture {
            stop,
            thread: Some(thread),
            format,
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let res = thread.join();
            Err(anyhow!(
                "el hilo WASAPI terminó antes de inicializar: {res:?}"
            ))
        }
    }
}

fn open_client(target: LoopbackTarget) -> Result<(AudioClient, StreamFormat, i64)> {
    match target {
        LoopbackTarget::Process { pid } => {
            let client =
                AudioClient::new_application_loopback_client(pid, true).with_context(|| {
                    format!("no se pudo crear el cliente de loopback del proceso {pid}")
                })?;
            // En loopback por proceso no hay formato de mezcla consultable; se pide 48 kHz estéreo
            // y WASAPI convierte (autoconvert).
            let fmt = StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                description: format!("loopback del proceso {pid} (árbol incluido)"),
            };
            Ok((client, fmt, 0))
        }
        LoopbackTarget::DefaultRender | LoopbackTarget::RenderIndex(_) => {
            let enumerator = DeviceEnumerator::new()?;
            let device = match target {
                LoopbackTarget::RenderIndex(i) => enumerator
                    .get_device_collection(Direction::Render)?
                    .get_device_at_index(i)
                    .with_context(|| format!("no existe el dispositivo de salida {i}"))?,
                _ => enumerator.get_default_device(Direction::Render)?,
            };
            let name = device
                .get_friendlyname()
                .unwrap_or_else(|_| "desconocido".into());
            let client = device.get_iaudioclient()?;
            let mix = client.get_mixformat()?;
            let (def_period, _min) = client.get_device_period()?;
            let fmt = StreamFormat {
                sample_rate: mix.get_samplespersec(),
                channels: mix.get_nchannels(),
                description: format!(
                    "loopback de «{name}» (mezcla: {} Hz, {} canales, {} bits, {:?})",
                    mix.get_samplespersec(),
                    mix.get_nchannels(),
                    mix.get_validbitspersample(),
                    mix.get_subformat().ok()
                ),
            };
            Ok((client, fmt, def_period))
        }
    }
}

fn capture_thread(
    target: LoopbackTarget,
    mut producer: SampleProducer,
    stop: Arc<AtomicBool>,
    init_tx: mpsc::Sender<Result<StreamFormat>>,
) -> Result<()> {
    let setup = || -> Result<_> {
        initialize_mta()
            .ok()
            .context("no se pudo inicializar COM (MTA)")?;
        let (mut client, fmt, period) = open_client(target)?;
        let wave = WaveFormat::new(
            32,
            32,
            SampleType::Float,
            fmt.sample_rate as usize,
            fmt.channels as usize,
            None,
        );
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: period,
        };
        // Loopback: cliente de un endpoint de salida inicializado en dirección Capture.
        client
            .initialize_client(&wave, Direction::Capture, mode, None)
            .context("initialize_client (loopback) falló")?;
        let event = client.set_get_eventhandle()?;
        let capture = client.get_audiocaptureclient()?;
        Ok((client, capture, event, wave, fmt))
    };

    let (client, capture, event, wave, fmt) = match setup() {
        Ok(v) => v,
        Err(e) => {
            let msg = format!("{e:#}");
            let _ = init_tx.send(Err(e));
            return Err(anyhow!(msg));
        }
    };

    client.start_stream()?;
    let _ = init_tx.send(Ok(fmt));

    let block_align = wave.get_blockalign() as usize;
    let mut bytes: Vec<u8> = Vec::new();
    let mut samples: Vec<f32> = Vec::new();

    while !stop.load(Ordering::Relaxed) {
        loop {
            let frames = capture.get_next_packet_size()?.unwrap_or(0) as usize;
            if frames == 0 {
                break;
            }
            if bytes.len() < frames * block_align {
                bytes.resize(frames * block_align, 0);
            }
            let (read, info) = capture.read_from_device(&mut bytes)?;
            if info.flags.data_discontinuity {
                producer.mark_discontinuity();
            }
            samples.clear();
            f32le_bytes_to_f32(&bytes[..read as usize * block_align], &mut samples);
            producer.push_slice(&samples);
        }
        // Sin audio reproduciéndose el evento puede no llegar: el timeout no es un error.
        let _ = event.wait_for_event(200);
    }

    client.stop_stream()?;
    Ok(())
}

/// Lista los endpoints WASAPI de salida y entrada con su formato de mezcla.
pub fn print_devices() -> Result<()> {
    initialize_mta()
        .ok()
        .context("no se pudo inicializar COM (MTA)")?;
    let enumerator = DeviceEnumerator::new()?;
    for (label, dir) in [
        ("Salida (loopback)", Direction::Render),
        ("Entrada", Direction::Capture),
    ] {
        let default_id = enumerator
            .get_default_device(dir)
            .and_then(|d| d.get_id())
            .ok();
        println!("WASAPI — {label}:");
        let collection = enumerator.get_device_collection(dir)?;
        for i in 0..collection.get_nbr_devices()? {
            let dev = collection.get_device_at_index(i)?;
            let name = dev.get_friendlyname().unwrap_or_else(|_| "?".into());
            let is_default = dev.get_id().ok() == default_id;
            let mix = dev
                .get_iaudioclient()
                .and_then(|c| c.get_mixformat())
                .map(|f| {
                    format!(
                        "{} Hz, {} can., {} bits",
                        f.get_samplespersec(),
                        f.get_nchannels(),
                        f.get_validbitspersample()
                    )
                })
                .unwrap_or_else(|e| format!("formato no disponible: {e}"));
            println!(
                "  [{i}] {name}{} — {mix}",
                if is_default { " (predeterminado)" } else { "" }
            );
        }
    }
    Ok(())
}
