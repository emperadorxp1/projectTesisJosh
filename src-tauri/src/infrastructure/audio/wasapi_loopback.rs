//! Captura de lo que suena en una salida (loopback WASAPI) o solo en una app (loopback por proceso).
//!
//! Los objetos COM se crean y usan dentro de un hilo propio. El hilo solo lee paquetes,
//! los convierte a f32 y los empuja a la cola acotada: sin red, disco ni trabajo pesado.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use wasapi::{
    AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat, initialize_mta,
};

use crate::audio::dsp::f32le_bytes_to_f32;
use crate::audio::queue::SampleProducer;
use crate::domain::audio::StreamFormat;
use crate::domain::ports::ActiveCapture;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub enum LoopbackTarget {
    /// Salida concreta por id de endpoint, o la predeterminada (`None`).
    Device(Option<String>),
    /// Solo el audio de un proceso y sus hijos.
    Process(u32),
}

pub struct LoopbackCapture {
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
    format: StreamFormat,
}

impl ActiveCapture for LoopbackCapture {
    fn format(&self) -> &StreamFormat {
        &self.format
    }

    fn failure(&self) -> Option<String> {
        self.failure.lock().ok().and_then(|f| f.clone())
    }

    fn stop(self: Box<Self>) {}
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn wasapi_err(context: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("{context}: {e}"))
}

/// Lanza el hilo de captura y espera a que el cliente quede inicializado.
pub fn start(target: LoopbackTarget, producer: SampleProducer) -> AppResult<LoopbackCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let failure = Arc::new(Mutex::new(None));
    let (init_tx, init_rx) = mpsc::channel::<AppResult<StreamFormat>>();
    let (stop_t, failure_t) = (stop.clone(), failure.clone());
    let thread = std::thread::Builder::new()
        .name("wasapi-loopback".into())
        .spawn(move || capture_thread(target, producer, stop_t, failure_t, init_tx))
        .map_err(|e| wasapi_err("no se pudo lanzar el hilo de captura", e))?;

    match init_rx.recv() {
        Ok(Ok(format)) => Ok(LoopbackCapture {
            stop,
            failure,
            thread: Some(thread),
            format,
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(AppError::Internal(
                "el hilo WASAPI terminó antes de inicializar".into(),
            ))
        }
    }
}

fn open_client(target: &LoopbackTarget) -> AppResult<(AudioClient, StreamFormat, i64)> {
    match target {
        LoopbackTarget::Process(pid) => {
            let client = AudioClient::new_application_loopback_client(*pid, true)
                .map_err(|e| wasapi_err(&format!("no se pudo capturar la app (PID {pid})"), e))?;
            // En loopback por proceso no hay formato de mezcla consultable: se piden 48 kHz
            // estéreo y WASAPI convierte (autoconvert). Validado en la fase 0 (D-017).
            let fmt = StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                description: format!("audio de la app con PID {pid} (árbol incluido)"),
            };
            Ok((client, fmt, 0))
        }
        LoopbackTarget::Device(id) => {
            let enumerator =
                DeviceEnumerator::new().map_err(|e| wasapi_err("enumerador WASAPI", e))?;
            let device = match id {
                Some(id) => enumerator.get_device(id),
                None => enumerator.get_default_device(Direction::Render),
            }
            .map_err(|e| wasapi_err("no se encontró la salida de audio", e))?;
            let name = device
                .get_friendlyname()
                .unwrap_or_else(|_| "desconocido".into());
            let client = device
                .get_iaudioclient()
                .map_err(|e| wasapi_err("cliente de audio", e))?;
            let mix = client
                .get_mixformat()
                .map_err(|e| wasapi_err("formato de mezcla", e))?;
            let (period, _) = client
                .get_device_period()
                .map_err(|e| wasapi_err("periodo", e))?;
            let fmt = StreamFormat {
                sample_rate: mix.get_samplespersec(),
                channels: mix.get_nchannels(),
                description: format!(
                    "loopback de «{name}» ({} Hz, {} canales)",
                    mix.get_samplespersec(),
                    mix.get_nchannels()
                ),
            };
            Ok((client, fmt, period))
        }
    }
}

fn capture_thread(
    target: LoopbackTarget,
    mut producer: SampleProducer,
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
    init_tx: mpsc::Sender<AppResult<StreamFormat>>,
) {
    let setup = || -> AppResult<_> {
        initialize_mta()
            .ok()
            .map_err(|e| wasapi_err("no se pudo inicializar COM", e))?;
        let (mut client, fmt, period) = open_client(&target)?;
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
            .map_err(|e| wasapi_err("no se pudo iniciar el loopback", e))?;
        let event = client
            .set_get_eventhandle()
            .map_err(|e| wasapi_err("evento WASAPI", e))?;
        let capture = client
            .get_audiocaptureclient()
            .map_err(|e| wasapi_err("cliente de captura", e))?;
        client
            .start_stream()
            .map_err(|e| wasapi_err("no se pudo arrancar el stream", e))?;
        Ok((client, capture, event, wave, fmt))
    };

    let (client, capture, event, wave, fmt) = match setup() {
        Ok(v) => v,
        Err(e) => {
            let _ = init_tx.send(Err(e));
            return;
        }
    };
    let _ = init_tx.send(Ok(fmt));

    let block_align = wave.get_blockalign() as usize;
    let mut bytes: Vec<u8> = Vec::with_capacity(48_000 * block_align / 10);
    let mut samples: Vec<f32> = Vec::with_capacity(48_000);
    let fail = |msg: String| {
        if let Ok(mut f) = failure.lock() {
            *f = Some(msg);
        }
    };

    'outer: while !stop.load(Ordering::Relaxed) {
        loop {
            let frames = match capture.get_next_packet_size() {
                Ok(n) => n.unwrap_or(0) as usize,
                Err(e) => {
                    // Típicamente AUDCLNT_E_DEVICE_INVALIDATED: dispositivo desconectado.
                    fail(format!("el dispositivo dejó de responder ({e})"));
                    break 'outer;
                }
            };
            if frames == 0 {
                break;
            }
            if bytes.len() < frames * block_align {
                bytes.resize(frames * block_align, 0);
            }
            match capture.read_from_device(&mut bytes) {
                Ok((read, info)) => {
                    if info.flags.data_discontinuity {
                        producer.mark_discontinuity();
                    }
                    samples.clear();
                    f32le_bytes_to_f32(&bytes[..read as usize * block_align], &mut samples);
                    producer.push_slice(&samples);
                }
                Err(e) => {
                    fail(format!("error leyendo el dispositivo ({e})"));
                    break 'outer;
                }
            }
        }
        // Sin audio reproduciéndose el evento puede no llegar: el timeout no es un error.
        let _ = event.wait_for_event(200);
    }
    let _ = client.stop_stream();
}
