//! Guiones del teleprompter: secciones ordenadas, validación y tokenización en palabras.

use serde::{Deserialize, Serialize};

use crate::domain::settings::SUPPORTED_LANGUAGES;
use crate::error::{AppError, AppResult};

pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_SECTIONS: usize = 200;
/// Límite del texto total de un guion (unas 30 000 palabras).
pub const MAX_CONTENT_CHARS: usize = 200_000;
pub const MAX_TARGET_MINUTES: f64 = 600.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionDraft {
    pub title: String,
    pub content: String,
}

/// Lo que envía el editor. Sin `id`, se crea un guion nuevo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptDraft {
    pub id: Option<String>,
    pub title: String,
    pub language: String,
    pub target_minutes: Option<f64>,
    pub sections: Vec<SectionDraft>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub id: String,
    pub title: String,
    pub language: String,
    pub target_minutes: Option<f64>,
    /// Aumenta en cada guardado: una posición guardada solo vale para su revisión.
    pub revision: i64,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScriptSummary {
    pub id: String,
    pub title: String,
    pub revision: i64,
    pub updated_at: String,
    pub sections: usize,
    pub words: usize,
}

impl ScriptDraft {
    pub fn validate(&self) -> AppResult<()> {
        let v = |m: &str| Err(AppError::Validation(m.into()));
        let title = self.title.trim();
        if title.is_empty() {
            return v("el guion necesita un título");
        }
        if title.chars().count() > MAX_TITLE_CHARS {
            return v("el título es demasiado largo");
        }
        if !SUPPORTED_LANGUAGES.contains(&self.language.as_str()) {
            return v("idioma de guion no soportado");
        }
        if let Some(t) = self.target_minutes
            && !(t > 0.0 && t <= MAX_TARGET_MINUTES)
        {
            return v("la duración objetivo debe estar entre 0 y 600 minutos");
        }
        if self.sections.is_empty() {
            return v("el guion necesita al menos una sección");
        }
        if self.sections.len() > MAX_SECTIONS {
            return v("demasiadas secciones");
        }
        if self
            .sections
            .iter()
            .any(|s| s.title.chars().count() > MAX_TITLE_CHARS)
        {
            return v("el título de una sección es demasiado largo");
        }
        let total: usize = self
            .sections
            .iter()
            .map(|s| s.content.chars().count())
            .sum();
        if total > MAX_CONTENT_CHARS {
            return v("el guion es demasiado largo");
        }
        Ok(())
    }
}

/// Palabras de un texto tal como se muestran (separadas por espacios en blanco).
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(String::from).collect()
}

impl Script {
    pub fn word_count(&self) -> usize {
        self.sections.iter().map(|s| words(&s.content).len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> ScriptDraft {
        ScriptDraft {
            id: None,
            title: "Defensa de tesis".into(),
            language: "es".into(),
            target_minutes: Some(20.0),
            sections: vec![SectionDraft {
                title: "Introducción".into(),
                content: "Buenos días a todos.".into(),
            }],
        }
    }

    #[test]
    fn valid_draft() {
        assert!(draft().validate().is_ok());
    }

    #[test]
    fn rejects_invalid_drafts() {
        type Change = Box<dyn Fn(&mut ScriptDraft)>;
        let cases: Vec<Change> = vec![
            Box::new(|d| d.title = "   ".into()),
            Box::new(|d| d.title = "x".repeat(201)),
            Box::new(|d| d.language = "fr".into()),
            Box::new(|d| d.target_minutes = Some(0.0)),
            Box::new(|d| d.target_minutes = Some(601.0)),
            Box::new(|d| d.sections.clear()),
            Box::new(|d| d.sections[0].content = "a".repeat(MAX_CONTENT_CHARS + 1)),
        ];
        for change in cases {
            let mut d = draft();
            change(&mut d);
            assert!(d.validate().is_err(), "{d:?}");
        }
    }

    #[test]
    fn words_split_on_any_whitespace() {
        assert_eq!(
            words("  Hola,\n\tmundo  ¿qué tal? "),
            ["Hola,", "mundo", "¿qué", "tal?"]
        );
        assert!(words("   ").is_empty());
    }
}
