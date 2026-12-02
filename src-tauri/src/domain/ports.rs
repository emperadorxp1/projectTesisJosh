//! Puertos del dominio: interfaces que implementan los adaptadores de `infrastructure`.
//!
//! Solo se definen los que ya tienen uso o una forma validada (D-016).
//! `AudioSource` se materializa como `AudioBackend` + `ActiveCapture` (fase 2).
//! `QuestionClassifier`, `AnswerGenerator` y `ScriptAligner` se añadirán
//! en sus fases.

use crate::audio::queue::SampleProducer;
use crate::domain::audio::{AudioApp, AudioDevices, AudioFrame, SourceSpec, StreamFormat};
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

/// Backend de audio del sistema (WASAPI + cpal en Windows; un doble en los tests).
pub trait AudioBackend: Send + Sync {
    fn list_devices(&self) -> AppResult<AudioDevices>;
    fn list_apps(&self) -> AppResult<Vec<AudioApp>>;
    /// Id del dispositivo predeterminado de entrada (`input = true`) o salida.
    fn default_device_id(&self, input: bool) -> AppResult<Option<String>>;
    /// Abre una fuente y empieza a empujar muestras entrelazadas f32 a `producer`.
    fn open(
        &self,
        spec: &SourceSpec,
        producer: SampleProducer,
    ) -> AppResult<Box<dyn ActiveCapture>>;
}

/// Captura en curso. Al soltarla o pararla, el dispositivo queda liberado.
pub trait ActiveCapture: Send {
    fn format(&self) -> &StreamFormat;
    /// Motivo si el dispositivo falló (desconectado, invalidado…).
    fn failure(&self) -> Option<String>;
    fn stop(self: Box<Self>);
}

/// Destino de los bloques de audio ya convertidos (la transcripción, en la fase 3).
pub trait FrameSink: Send {
    fn push(&mut self, frame: AudioFrame);
}
