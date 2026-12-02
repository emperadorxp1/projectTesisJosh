//! Backend de audio simulado para tests: genera un tono en un hilo, como un dispositivo real.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::audio::queue::SampleProducer;
use crate::domain::audio::{AudioApp, AudioDevices, DeviceInfo, SourceSpec, StreamFormat};
use crate::domain::ports::{ActiveCapture, AudioBackend};
use crate::error::{AppError, AppResult};

#[derive(Default)]
pub struct FakeShared {
    /// Capturas abiertas ahora mismo (para comprobar que se liberan).
    pub active: AtomicUsize,
    pub opens: AtomicUsize,
    /// Número de apertura (1, 2, …) que debe fallar; 0 = ninguna.
    pub fail_open_number: AtomicUsize,
    /// Las próximas N aperturas fallan.
    pub fail_next_opens: AtomicUsize,
    /// Al incrementarla, fallan todas las capturas abiertas antes (las nuevas no).
    pub break_epoch: AtomicUsize,
    /// Todas las capturas, también las nuevas, fallan en cuanto se consultan (dispositivo inestable).
    pub flaky: AtomicBool,
    pub default_input: Mutex<Option<String>>,
    pub default_output: Mutex<Option<String>>,
}

pub struct FakeBackend {
    pub shared: Arc<FakeShared>,
    /// Muestras por bloque de 10 ms (entrelazadas) que empuja cada captura.
    pub block: usize,
    pub amplitude: f32,
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeBackend {
    pub fn new() -> Self {
        let shared = FakeShared::default();
        *shared.default_input.lock().unwrap() = Some("mic-1".into());
        *shared.default_output.lock().unwrap() = Some("out-1".into());
        Self {
            shared: Arc::new(shared),
            block: 960,
            amplitude: 0.5,
        }
    }
}

impl AudioBackend for FakeBackend {
    fn list_devices(&self) -> AppResult<AudioDevices> {
        Ok(AudioDevices {
            inputs: vec![DeviceInfo {
                id: "mic-1".into(),
                name: "Micrófono falso".into(),
                is_default: true,
            }],
            outputs: vec![DeviceInfo {
                id: "out-1".into(),
                name: "Altavoces falsos".into(),
                is_default: true,
            }],
        })
    }

    fn list_apps(&self) -> AppResult<Vec<AudioApp>> {
        Ok(vec![AudioApp {
            pid: 1234,
            name: "Zoom".into(),
            active: true,
        }])
    }

    fn default_device_id(&self, input: bool) -> AppResult<Option<String>> {
        let slot = if input {
            &self.shared.default_input
        } else {
            &self.shared.default_output
        };
        Ok(slot.lock().unwrap().clone())
    }

    fn open(
        &self,
        spec: &SourceSpec,
        mut producer: SampleProducer,
    ) -> AppResult<Box<dyn ActiveCapture>> {
        let n = self.shared.opens.fetch_add(1, Ordering::SeqCst) + 1;
        if self.shared.fail_open_number.load(Ordering::SeqCst) == n {
            return Err(AppError::Validation(format!(
                "apertura {n} fallida: {spec:?}"
            )));
        }
        if self.shared.fail_next_opens.load(Ordering::SeqCst) > 0 {
            self.shared.fail_next_opens.fetch_sub(1, Ordering::SeqCst);
            return Err(AppError::Validation(format!(
                "dispositivo no disponible: {spec:?}"
            )));
        }
        self.shared.active.fetch_add(1, Ordering::SeqCst);
        let stop = Arc::new(AtomicBool::new(false));
        let (stop_t, block, amp) = (stop.clone(), self.block, self.amplitude);
        let thread = std::thread::spawn(move || {
            let buf = vec![amp; block];
            while !stop_t.load(Ordering::Relaxed) {
                producer.push_slice(&buf);
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let epoch = self.shared.break_epoch.load(Ordering::SeqCst);
        Ok(Box::new(FakeCapture {
            epoch,
            shared: self.shared.clone(),
            stop,
            thread: Some(thread),
            format: StreamFormat {
                sample_rate: 48_000,
                channels: 2,
                description: "falso".into(),
            },
        }))
    }
}

struct FakeCapture {
    epoch: usize,
    shared: Arc<FakeShared>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    format: StreamFormat,
}

impl ActiveCapture for FakeCapture {
    fn format(&self) -> &StreamFormat {
        &self.format
    }

    fn failure(&self) -> Option<String> {
        let broken = self.shared.break_epoch.load(Ordering::SeqCst) > self.epoch
            || self.shared.flaky.load(Ordering::SeqCst);
        broken.then(|| "desconectado".to_string())
    }

    fn stop(self: Box<Self>) {}
}

impl Drop for FakeCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.shared.active.fetch_sub(1, Ordering::SeqCst);
    }
}
