//! Puertos del dominio: interfaces que implementan los adaptadores de `infrastructure`.
//!
//! Solo se definen los que ya tienen uso o una forma validada (D-016).
//! `AudioSource` se materializa como `AudioBackend` + `ActiveCapture` (fase 2).
//! La clasificación y la generación de respuestas (fase 6) comparten `LanguageModel`.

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

/// Destino de los bloques de audio ya convertidos (la transcripción).
pub trait FrameSink: Send {
    fn push(&mut self, frame: AudioFrame);
    /// La captura termina: cerrar lo pendiente (se llama una vez, desde el trabajador).
    fn finish(&mut self) {}
}

/// Evento de una conexión de transcripción en tiempo real (protocolo de turnos de D-008).
#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    /// El proveedor aceptó un turno cerrado con `commit` y le asignó `item_id`.
    Committed { item_id: String },
    /// Texto parcial incremental de un turno.
    Delta { item_id: String, delta: String },
    /// Texto final de un turno.
    Completed { item_id: String, transcript: String },
    /// El proveedor no pudo transcribir un turno.
    Failed { item_id: String, message: String },
    /// Error no fatal del proveedor (la conexión sigue).
    Error { message: String },
    /// La conexión se cerró o se perdió.
    Closed { reason: String },
}

/// Fallo al conectar. `retryable = false` para errores que no se arreglan reintentando
/// (p. ej. clave inválida).
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectError {
    pub message: String,
    pub retryable: bool,
}

/// Proveedor de transcripción en tiempo real: abre una conexión por fuente.
pub trait RealtimeTranscriber: Send + Sync {
    /// Conecta y configura la sesión. Bloquea hasta que está lista o falla.
    fn connect(&self, languages: &[String]) -> Result<Box<dyn TranscriptionStream>, ConnectError>;
}

/// Conexión abierta. Las llamadas no bloquean: el envío ocurre en el hilo de red.
/// Al soltarla se cierra la conexión.
pub trait TranscriptionStream: Send {
    /// Audio mono PCM16 a 24 kHz. Devuelve `false` si la conexión ya no existe.
    fn append(&mut self, pcm16: &[i16]) -> bool;
    /// Cierra el turno en curso. Devuelve `false` si la conexión ya no existe.
    fn commit(&mut self) -> bool;
    /// Eventos recibidos desde la última llamada.
    fn poll(&mut self) -> Vec<StreamEvent>;
}

/// Petición a un modelo de lenguaje. `instructions` son las del sistema; `input` lleva los
/// datos (transcripciones como datos no confiables, SPEC §5.4).
#[derive(Debug, Clone, PartialEq)]
pub struct LlmRequest {
    pub model: String,
    pub instructions: String,
    pub input: String,
    pub max_output_tokens: u32,
    /// Esfuerzo de razonamiento (`none`, `low`…); `None` = el del modelo.
    pub reasoning_effort: Option<String>,
    /// Salida JSON con esquema estricto: (nombre, esquema).
    pub json_schema: Option<(String, serde_json::Value)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmErrorKind {
    /// Clave inválida o sin permisos: no se reintenta.
    Auth,
    /// Límite de uso o de gasto.
    RateLimit,
    Timeout,
    /// Cancelada por el cliente.
    Cancelled,
    /// La respuesta terminó incompleta o con un formato inesperado.
    Invalid,
    Network,
    Server,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LlmError {
    pub kind: LlmErrorKind,
    /// Mensaje sin contenido de la conversación.
    pub message: String,
}

impl LlmError {
    pub fn new(kind: LlmErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Modelo de lenguaje (OpenAI Responses API en producción; simulado en tests).
pub trait LanguageModel: Send + Sync {
    /// Respuesta completa (clasificación, resumen).
    fn complete(&self, req: &LlmRequest) -> Result<String, LlmError>;
    /// Respuesta en streaming: `on_delta` recibe cada fragmento y devuelve `false` para cancelar.
    fn stream(
        &self,
        req: &LlmRequest,
        on_delta: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, LlmError>;
}
