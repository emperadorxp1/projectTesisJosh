//! Puertos del dominio: interfaces que implementan los adaptadores de `infrastructure`.
//!
//! Solo se definen los que ya tienen uso o una forma validada en el spike (D-016).
//! `AudioSource`, `QuestionClassifier`, `AnswerGenerator` y `ScriptAligner` se añadirán
//! en sus fases.

use crate::domain::events::{AudioSourceKind, EventEnvelope};
use crate::error::AppResult;

/// Proveedores de IA cuya credencial puede guardarse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
}

impl Provider {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "openai" => Some(Provider::OpenAi),
            _ => None,
        }
    }

    pub fn id(&self) -> &'static str {
        match self {
            Provider::OpenAi => "openai",
        }
    }
}

/// Almacén de credenciales. Nunca expone el secreto fuera del backend.
pub trait SecretStore: Send + Sync {
    fn set(&self, provider: Provider, secret: &str) -> AppResult<()>;
    fn get(&self, provider: Provider) -> AppResult<Option<String>>;
    fn delete(&self, provider: Provider) -> AppResult<bool>;
}

/// Destino de los eventos hacia la interfaz (Tauri en la app, memoria en los tests).
pub trait EventSink: Send + Sync {
    fn emit(&self, envelope: &EventEnvelope);
}

/// Evento de un transcriptor (forma validada en `spikes/audio-spike`).
#[derive(Debug, Clone, PartialEq)]
pub enum TranscriberEvent {
    Partial {
        segment_id: String,
        text: String,
        start_ms: u64,
        end_ms: u64,
    },
    Final {
        segment_id: String,
        text: String,
        start_ms: u64,
        end_ms: u64,
    },
    Error {
        message: String,
    },
}

/// Transcriptor en tiempo real de una fuente de audio.
pub trait Transcriber: Send {
    fn source(&self) -> AudioSourceKind;
    /// Audio mono PCM16 a `sample_rate`.
    fn send_audio(&mut self, pcm16: &[i16], sample_rate: u32);
    /// Eventos producidos desde la última llamada.
    fn poll_events(&mut self) -> Vec<TranscriberEvent>;
    /// Cierra el turno en curso al terminar la captura.
    fn finish(&mut self) {}
}
