//! Envía los eventos del dominio a la interfaz mediante eventos de Tauri.

use tauri::{AppHandle, Emitter};

use crate::domain::events::EventEnvelope;
use crate::domain::ports::EventSink;

pub struct TauriEventSink {
    app: AppHandle,
}

impl TauriEventSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl EventSink for TauriEventSink {
    fn emit(&self, envelope: &EventEnvelope) {
        if let Err(e) = self.app.emit(envelope.event.name(), envelope) {
            tracing::warn!(
                event = envelope.event.name(),
                "no se pudo emitir el evento: {e}"
            );
        }
    }
}
