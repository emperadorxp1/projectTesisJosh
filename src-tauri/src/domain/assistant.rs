//! Asistente de preguntas (SPEC §5.3, §5.4): clasificación, preguntas, respuestas y preferencias.

use serde::{Deserialize, Serialize};

use crate::domain::events::AudioSourceKind;
use crate::error::{AppError, AppResult};

/// Resultado de la clasificación estructurada (JSON de SPEC §5.3). La confianza es orientativa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionClassification {
    pub is_question: bool,
    /// Pregunta reformulada de forma autónoma (sin depender del contexto).
    pub question: String,
    pub requires_response: bool,
    pub confidence: f32,
    pub category: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionOrigin {
    /// Detectada en la transcripción.
    Auto,
    /// Escrita o seleccionada por el usuario.
    Manual,
}

/// En qué se basa una respuesta (SPEC §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerBasis {
    Conversation,
    General,
    Mixed,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStatus {
    Completed,
    Cancelled,
    Failed,
}

/// Evento `question_detected`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DetectedQuestion {
    pub question_id: u64,
    pub text: String,
    pub source: Option<AudioSourceKind>,
    pub origin: QuestionOrigin,
    pub confidence: Option<f32>,
    pub category: Option<String>,
}

/// Evento `answer_delta`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnswerDelta {
    pub question_id: u64,
    pub delta: String,
}

/// Evento `answer_completed` (también cancelada o fallida).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnswerCompleted {
    pub question_id: u64,
    pub status: AnswerStatus,
    pub text: String,
    pub basis: AnswerBasis,
    pub message: Option<String>,
}

/// Preferencias del asistente (guardadas en `settings` como JSON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AssistantPrefs {
    /// Detectar preguntas automáticamente durante la captura.
    pub auto_detect: bool,
    /// Analizar también el micrófono propio (por defecto no, SPEC §5.3).
    pub include_mic: bool,
    pub classify_model: String,
    pub answer_model: String,
    /// Esfuerzo de razonamiento de ambos modelos (`none` = el más rápido; vacío = el del modelo).
    pub reasoning_effort: String,
    /// Idioma de las respuestas: "auto" (el de la pregunta), "es" o "en".
    pub answer_language: String,
    /// Confianza mínima de la clasificación para responder automáticamente.
    pub min_confidence: f32,
}

impl Default for AssistantPrefs {
    fn default() -> Self {
        Self {
            auto_detect: true,
            include_mic: false,
            classify_model: "gpt-6-luna".into(),
            answer_model: "gpt-6.1-terra".into(),
            reasoning_effort: "none".into(),
            answer_language: "auto".into(),
            min_confidence: 0.6,
        }
    }
}

impl AssistantPrefs {
    pub fn validate(&self) -> AppResult<()> {
        let model_ok = |m: &str| {
            !m.is_empty()
                && m.len() <= 64
                && m.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        };
        if !model_ok(&self.classify_model) || !model_ok(&self.answer_model) {
            return Err(AppError::Validation("nombre de modelo no válido".into()));
        }
        if !matches!(
            self.reasoning_effort.as_str(),
            "" | "none" | "minimal" | "low" | "medium" | "high"
        ) {
            return Err(AppError::Validation(
                "nivel de razonamiento no válido".into(),
            ));
        }
        if !matches!(self.answer_language.as_str(), "auto" | "es" | "en") {
            return Err(AppError::Validation(
                "idioma de respuesta no soportado".into(),
            ));
        }
        if !(0.0..=1.0).contains(&self.min_confidence) {
            return Err(AppError::Validation(
                "la confianza mínima debe estar entre 0 y 1".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_validation() {
        assert!(AssistantPrefs::default().validate().is_ok());
        let bad = AssistantPrefs {
            answer_model: "gpt 6; rm".into(),
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        let bad = AssistantPrefs {
            answer_language: "fr".into(),
            ..Default::default()
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn classification_parses_spec_json() {
        let c: QuestionClassification = serde_json::from_str(
            r#"{"is_question":true,"question":"¿Cómo funciona el ORM de Odoo?","requires_response":true,"confidence":0.93,"category":"technical"}"#,
        )
        .unwrap();
        assert!(c.is_question && c.requires_response);
        assert_eq!(c.category, "technical");
    }

    #[test]
    fn missing_pref_fields_use_defaults() {
        let p: AssistantPrefs = serde_json::from_str(r#"{"include_mic":true}"#).unwrap();
        assert!(p.include_mic);
        assert_eq!(p.answer_model, "gpt-6.1-terra");
    }
}
