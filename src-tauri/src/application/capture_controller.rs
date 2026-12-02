//! Casos de uso de captura: como máximo una sesión a la vez, validación y control por `session_id`.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::application::capture_session::{CaptureSession, SessionOptions};
use crate::domain::audio::{AudioApp, AudioDevices, AudioFrame, CaptureConfig};
use crate::domain::ports::{AudioBackend, EventSink, FrameSink};
use crate::error::{AppError, AppResult};

/// Destino provisional de los bloques de audio: se descartan (la transcripción llega en la fase 3).
pub struct DiscardFrames;

impl FrameSink for DiscardFrames {
    fn push(&mut self, _frame: AudioFrame) {}
}

pub struct CaptureController {
    backend: Arc<dyn AudioBackend>,
    slot: Mutex<Option<CaptureSession>>,
    options: SessionOptions,
}

impl CaptureController {
    pub fn new(backend: Arc<dyn AudioBackend>, options: SessionOptions) -> Self {
        Self {
            backend,
            slot: Mutex::new(None),
            options,
        }
    }

    fn slot(&self) -> AppResult<MutexGuard<'_, Option<CaptureSession>>> {
        self.slot
            .lock()
            .map_err(|_| AppError::Internal("estado de captura bloqueado".into()))
    }

    pub fn list_devices(&self) -> AppResult<AudioDevices> {
        self.backend.list_devices()
    }

    pub fn list_apps(&self) -> AppResult<Vec<AudioApp>> {
        self.backend.list_apps()
    }

    /// Hay una captura en curso (no terminada).
    pub fn is_running(&self) -> bool {
        self.slot()
            .map(|s| s.as_ref().is_some_and(|c| !c.is_finished()))
            .unwrap_or(false)
    }

    /// Valida la configuración y arranca la captura. Devuelve el `session_id`.
    pub fn start(&self, sink: Arc<dyn EventSink>, config: &CaptureConfig) -> AppResult<String> {
        let specs = config.sources()?;
        let mut slot = self.slot()?;
        if slot.as_ref().is_some_and(|c| !c.is_finished()) {
            return Err(AppError::Conflict("ya hay una captura en curso".into()));
        }
        // Una sesión terminada sola (p. ej. por fallo) se libera antes de empezar otra.
        if let Some(old) = slot.take() {
            old.stop();
        }
        let session = CaptureSession::start(
            self.backend.clone(),
            sink,
            Box::new(DiscardFrames),
            specs,
            self.options.clone(),
        )?;
        let id = session.session_id.clone();
        *slot = Some(session);
        Ok(id)
    }

    /// Detiene la sesión indicada. Idempotente si ya no hay sesión.
    pub fn stop(&self, session_id: &str) -> AppResult<()> {
        let mut slot = self.slot()?;
        match slot.as_ref() {
            None => Ok(()),
            Some(c) if c.session_id != session_id => Err(AppError::Validation(
                "la sesión indicada no es la activa".into(),
            )),
            Some(_) => {
                if let Some(c) = slot.take() {
                    c.stop();
                }
                Ok(())
            }
        }
    }

    pub fn set_paused(&self, session_id: &str, paused: bool) -> AppResult<()> {
        let slot = self.slot()?;
        match slot.as_ref() {
            Some(c) if c.session_id == session_id && !c.is_finished() => {
                c.set_paused(paused);
                Ok(())
            }
            _ => Err(AppError::Validation(
                "no hay una captura activa con ese id".into(),
            )),
        }
    }

    /// Detiene cualquier captura (al cerrar la aplicación).
    pub fn shutdown(&self) {
        if let Ok(mut slot) = self.slot.lock()
            && let Some(c) = slot.take()
        {
            c.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use super::*;
    use crate::domain::audio::{MicTarget, RemoteTarget};
    use crate::domain::events::EventEnvelope;
    use crate::infrastructure::audio::fake::FakeBackend;

    struct NullSink;
    impl EventSink for NullSink {
        fn emit(&self, _: &EventEnvelope) {}
    }

    fn setup() -> (Arc<FakeBackend>, CaptureController) {
        let backend = Arc::new(FakeBackend::new());
        let opts = SessionOptions {
            tick: Duration::from_millis(5),
            reconnect_backoff: vec![Duration::from_millis(5)],
            ..Default::default()
        };
        (backend.clone(), CaptureController::new(backend, opts))
    }

    fn config(consent: bool) -> CaptureConfig {
        CaptureConfig {
            mic: Some(MicTarget { device_id: None }),
            remote: Some(RemoteTarget::System { device_id: None }),
            consent,
        }
    }

    #[test]
    fn rejects_without_consent_and_opens_nothing() {
        let (backend, c) = setup();
        assert!(matches!(
            c.start(Arc::new(NullSink), &config(false)),
            Err(AppError::Validation(_))
        ));
        assert_eq!(backend.shared.opens.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn only_one_session_at_a_time() {
        let (backend, c) = setup();
        let id = c.start(Arc::new(NullSink), &config(true)).unwrap();
        assert!(c.is_running());
        assert!(matches!(
            c.start(Arc::new(NullSink), &config(true)),
            Err(AppError::Conflict(_))
        ));
        assert!(c.stop("otra").is_err());
        c.stop(&id).unwrap();
        assert!(!c.is_running());
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
        c.stop(&id).unwrap(); // idempotente
        let id2 = c.start(Arc::new(NullSink), &config(true)).unwrap();
        assert_ne!(id, id2);
        c.shutdown();
        assert_eq!(backend.shared.active.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn pause_requires_matching_active_session() {
        let (_backend, c) = setup();
        assert!(c.set_paused("x", true).is_err());
        let id = c.start(Arc::new(NullSink), &config(true)).unwrap();
        c.set_paused(&id, true).unwrap();
        assert!(c.set_paused("otra", false).is_err());
        c.shutdown();
    }
}
