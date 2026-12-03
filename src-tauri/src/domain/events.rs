//! Sobre de eventos versionado hacia el frontend (SPEC §6).
//!
//! Forma serializada:
//! `{ "schema_version": 1, "session_id": "...", "sequence": 42, "type": "transcript_final", "payload": {...} }`
//! El nombre del evento Tauri es el mismo que `type`.

use serde::Serialize;

use crate::domain::assistant::{AnswerCompleted, AnswerDelta, DetectedQuestion};
use crate::domain::hybrid::HybridState;
use crate::domain::teleprompter::TeleprompterState;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioSourceKind {
    LocalMic,
    RemoteAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Starting,
    Running,
    /// Captura en pausa: dispositivos liberados.
    Paused,
    /// Un dispositivo falló o cambió; reintentando.
    Reconnecting,
    Stopped,
}

/// Nivel de una fuente (máx. ~10 por segundo y fuente, SPEC §6). Nunca lleva audio.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioLevel {
    pub source: AudioSourceKind,
    pub rms_dbfs: f32,
    pub peak_dbfs: f32,
    pub silent: bool,
    /// Ocupación máxima de la cola en la ventana (0–1). Debe mantenerse baja.
    pub queue_fill: f32,
    /// Muestras descartadas por saturación desde el inicio de la sesión.
    pub dropped_samples: u64,
}

/// Estado de la transcripción de una fuente. Si la IA no está disponible, la captura sigue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionState {
    /// No se transcribe esta fuente (modo demo, desactivada o sin clave).
    Disabled,
    Connecting,
    Connected,
    /// Conexión perdida: reintentando con espera creciente.
    Reconnecting,
    /// Reintentos agotados o error no recuperable: la IA no está disponible.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptionStatus {
    pub source: AudioSourceKind,
    pub state: TranscriptionState,
    /// Motivo legible (sin secretos ni contenido).
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptSegment {
    pub segment_id: String,
    pub source: AudioSourceKind,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub enum AppEvent {
    SessionStatus { status: SessionStatus, demo: bool },
    TranscriptPartial(TranscriptSegment),
    TranscriptFinal(TranscriptSegment),
    SessionError { code: String, message: String },
    AudioLevel(AudioLevel),
    TranscriptionStatus(TranscriptionStatus),
    ScriptPositionChanged(TeleprompterState),
    QuestionDetected(DetectedQuestion),
    AnswerDelta(AnswerDelta),
    AnswerCompleted(AnswerCompleted),
    HybridStateChanged(HybridState),
}

impl AppEvent {
    /// Nombre del evento (igual al campo `type` serializado).
    pub fn name(&self) -> &'static str {
        match self {
            AppEvent::SessionStatus { .. } => "session_status",
            AppEvent::TranscriptPartial(_) => "transcript_partial",
            AppEvent::TranscriptFinal(_) => "transcript_final",
            AppEvent::SessionError { .. } => "session_error",
            AppEvent::AudioLevel(_) => "audio_level",
            AppEvent::TranscriptionStatus(_) => "transcription_status",
            AppEvent::QuestionDetected(_) => "question_detected",
            AppEvent::AnswerDelta(_) => "answer_delta",
            AppEvent::AnswerCompleted(_) => "answer_completed",
            AppEvent::ScriptPositionChanged(_) => "script_position_changed",
            AppEvent::HybridStateChanged(_) => "hybrid_state_changed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventEnvelope {
    pub schema_version: u32,
    pub session_id: String,
    pub sequence: u64,
    #[serde(flatten)]
    pub event: AppEvent,
}

/// Numera los eventos de una sesión de forma monotónica.
#[derive(Debug)]
pub struct EventSequencer {
    session_id: String,
    next: u64,
}

impl EventSequencer {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            next: 1,
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn wrap(&mut self, event: AppEvent) -> EventEnvelope {
        let sequence = self.next;
        self.next += 1;
        EventEnvelope {
            schema_version: SCHEMA_VERSION,
            session_id: self.session_id.clone(),
            sequence,
            event,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn envelope_matches_spec_shape() {
        let mut seq = EventSequencer::new("session-1");
        let env = seq.wrap(AppEvent::TranscriptFinal(TranscriptSegment {
            segment_id: "segment-1".into(),
            source: AudioSourceKind::RemoteAudio,
            start_ms: 1200,
            end_ms: 3500,
            text: "¿Cómo funciona el ORM?".into(),
        }));
        assert_eq!(env.event.name(), "transcript_final");
        assert_eq!(
            serde_json::to_value(&env).unwrap(),
            json!({
                "schema_version": 1,
                "session_id": "session-1",
                "sequence": 1,
                "type": "transcript_final",
                "payload": {
                    "segment_id": "segment-1",
                    "source": "remote_audio",
                    "start_ms": 1200,
                    "end_ms": 3500,
                    "text": "¿Cómo funciona el ORM?"
                }
            })
        );
    }

    #[test]
    fn sequence_increases() {
        let mut seq = EventSequencer::new("s");
        let a = seq.wrap(AppEvent::SessionStatus {
            status: SessionStatus::Starting,
            demo: true,
        });
        let b = seq.wrap(AppEvent::SessionStatus {
            status: SessionStatus::Running,
            demo: true,
        });
        assert_eq!((a.sequence, b.sequence), (1, 2));
        assert_eq!(
            serde_json::to_value(&b).unwrap()["payload"],
            json!({ "status": "running", "demo": true })
        );
    }

    #[test]
    fn names_match_serialized_type() {
        let events = [
            AppEvent::SessionStatus {
                status: SessionStatus::Stopped,
                demo: false,
            },
            AppEvent::SessionError {
                code: "x".into(),
                message: "y".into(),
            },
            AppEvent::TranscriptionStatus(TranscriptionStatus {
                source: AudioSourceKind::LocalMic,
                state: TranscriptionState::Unavailable,
                message: None,
            }),
        ];
        for e in events {
            let v = serde_json::to_value(EventSequencer::new("s").wrap(e.clone())).unwrap();
            assert_eq!(v["type"], e.name());
        }
    }
}
