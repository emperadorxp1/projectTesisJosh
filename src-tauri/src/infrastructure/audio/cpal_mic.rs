//! Captura de micrófono con cpal. El stream vive en un hilo propio (no es `Send` en todas las
//! plataformas); el callback solo convierte a f32 en un buffer preasignado y empuja a la cola.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{DeviceId, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};

use crate::audio::queue::SampleProducer;
use crate::domain::audio::StreamFormat;
use crate::domain::ports::ActiveCapture;
use crate::error::{AppError, AppResult};

pub struct MicCapture {
    stop: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
    format: StreamFormat,
}

impl ActiveCapture for MicCapture {
    fn format(&self) -> &StreamFormat {
        &self.format
    }

    fn failure(&self) -> Option<String> {
        self.failure.lock().ok().and_then(|f| f.clone())
    }

    fn stop(self: Box<Self>) {}
}

impl Drop for MicCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn find_device(device_id: Option<&str>) -> AppResult<cpal::Device> {
    let host = cpal::default_host();
    match device_id {
        // En WASAPI el id de cpal es el mismo id de endpoint que usa el crate `wasapi`.
        Some(id) => {
            let parsed: DeviceId = format!("wasapi:{id}")
                .parse()
                .map_err(|e| AppError::Validation(format!("id de micrófono inválido: {e}")))?;
            host.device_by_id(&parsed).ok_or_else(|| {
                AppError::Validation("el micrófono elegido no está disponible".into())
            })
        }
        None => host
            .default_input_device()
            .ok_or_else(|| AppError::Validation("no hay micrófono predeterminado".into())),
    }
}

pub fn start(device_id: Option<String>, producer: SampleProducer) -> AppResult<MicCapture> {
    let stop = Arc::new(AtomicBool::new(false));
    let failure = Arc::new(Mutex::new(None));
    let (init_tx, init_rx) = mpsc::channel::<AppResult<StreamFormat>>();
    let (stop_t, failure_t) = (stop.clone(), failure.clone());
    let thread = std::thread::Builder::new()
        .name("cpal-mic".into())
        .spawn(move || {
            let stream = match open_stream(device_id.as_deref(), producer, failure_t) {
                Ok((stream, fmt)) => {
                    let _ = init_tx.send(Ok(fmt));
                    stream
                }
                Err(e) => {
                    let _ = init_tx.send(Err(e));
                    return;
                }
            };
            while !stop_t.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
            drop(stream); // libera el dispositivo
        })
        .map_err(|e| AppError::Internal(format!("no se pudo lanzar el hilo del micrófono: {e}")))?;

    match init_rx.recv() {
        Ok(Ok(format)) => Ok(MicCapture {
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
                "el hilo del micrófono terminó antes de inicializar".into(),
            ))
        }
    }
}

fn open_stream(
    device_id: Option<&str>,
    producer: SampleProducer,
    failure: Arc<Mutex<Option<String>>>,
) -> AppResult<(cpal::Stream, StreamFormat)> {
    let device = find_device(device_id)?;
    let name = device
        .description()
        .map(|d| d.to_string())
        .unwrap_or_else(|_| "?".into());
    let supported = device
        .default_input_config()
        .map_err(|e| AppError::Validation(format!("el micrófono no está disponible: {e}")))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let format = StreamFormat {
        sample_rate: config.sample_rate,
        channels: config.channels,
        description: format!(
            "micrófono «{name}» ({} Hz, {} canales)",
            config.sample_rate, config.channels
        ),
    };
    let stream = match sample_format {
        SampleFormat::F32 => build::<f32>(&device, &config, producer, failure),
        SampleFormat::I16 => build::<i16>(&device, &config, producer, failure),
        SampleFormat::I32 => build::<i32>(&device, &config, producer, failure),
        SampleFormat::U16 => build::<u16>(&device, &config, producer, failure),
        other => {
            return Err(AppError::Validation(format!(
                "formato de micrófono no soportado: {other}"
            )));
        }
    }?;
    stream
        .play()
        .map_err(|e| AppError::Internal(format!("no se pudo arrancar el micrófono: {e}")))?;
    Ok((stream, format))
}

fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut producer: SampleProducer,
    failure: Arc<Mutex<Option<String>>>,
) -> AppResult<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    // Preasignado para ~1 s: el callback no reserva memoria en condiciones normales.
    let mut scratch: Vec<f32> =
        Vec::with_capacity(config.sample_rate as usize * config.channels as usize);
    let marker = producer.discontinuity_marker();
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                scratch.clear();
                scratch.extend(data.iter().map(|&s| s.to_sample::<f32>()));
                producer.push_slice(&scratch);
            },
            move |err: cpal::Error| match err.kind() {
                // En WASAPI, `Xrun` es el flag de discontinuidad del dispositivo: se pierde un
                // trozo de audio pero el stream sigue vivo. No es una desconexión.
                ErrorKind::Xrun => marker.mark(),
                // El stream se redirigió solo y sigue activo.
                ErrorKind::DeviceChanged => {}
                _ => {
                    if let Ok(mut f) = failure.lock() {
                        *f = Some(format!("el micrófono dejó de responder ({err})"));
                    }
                }
            },
            None,
        )
        .map_err(|e| AppError::Validation(format!("no se pudo abrir el micrófono: {e}")))
}
