//! Modo híbrido (SPEC §5.6): exposición con teleprompter y asistencia de preguntas remotas.

use serde::{Deserialize, Serialize};

use crate::domain::audio::{MicTarget, RemoteTarget};

/// Estado de la sesión híbrida (diagrama de SPEC §5.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HybridPhase {
    Idle,
    Presenting,
    Paused,
    QuestionPending,
    Answering,
    Completed,
}

impl HybridPhase {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Presenting | Self::Paused | Self::QuestionPending | Self::Answering
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HybridQuestionStatus {
    /// En cola o esperando el primer texto de la respuesta.
    Pending,
    Answering,
    Answered,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HybridQuestion {
    pub question_id: u64,
    pub text: String,
    pub status: HybridQuestionStatus,
    pub message: Option<String>,
}

/// Preferencias del modo híbrido (`hybrid.prefs`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HybridPrefs {
    /// Pausar el guion al llegar una pregunta. Desactivada por defecto (SPEC §5.6).
    pub auto_pause: bool,
}

/// Estado publicado en `hybrid_state_changed`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HybridState {
    pub phase: HybridPhase,
    /// Pregunta mostrada en el teleprompter.
    pub current: Option<HybridQuestion>,
    /// Preguntas posteriores (cola acotada).
    pub queue: Vec<HybridQuestion>,
    /// Preguntas descartadas por cola llena.
    pub dropped: u32,
    pub auto_pause: bool,
    /// El guion está pausado porque llegó una pregunta.
    pub paused_by_question: bool,
}

/// Configuración de `start_hybrid`. El consentimiento es obligatorio.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HybridConfig {
    pub script_id: String,
    pub mic: MicTarget,
    pub remote: RemoteTarget,
    pub consent: bool,
}

/// Acciones de la interfaz sobre la sesión híbrida.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum HybridAction {
    /// Retomar el guion desde el cursor guardado.
    Resume,
    /// Descartar una pregunta (la actual o una de la cola).
    Dismiss { question_id: u64 },
    /// Pasar a la siguiente pregunta de la cola.
    AnswerNext,
    /// Volver a generar la respuesta de la pregunta actual.
    Retry,
}
