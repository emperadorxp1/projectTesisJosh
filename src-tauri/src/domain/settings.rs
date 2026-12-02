//! Ajustes de la aplicación: claves conocidas, valores por defecto y validación.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const KEY_UI_LANGUAGE: &str = "ui.language";
pub const KEY_TRANSCRIPTION_LANGUAGES: &str = "transcription.languages";
pub const KEY_DEMO_MODE: &str = "demo_mode";

pub const SUPPORTED_LANGUAGES: [&str; 2] = ["es", "en"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Idioma de la interfaz y de las respuestas: "es" | "en".
    pub ui_language: String,
    /// Idiomas que se indican al proveedor de transcripción.
    pub transcription_languages: Vec<String>,
    /// Modo demo: usa datos simulados en lugar de audio y servicios reales.
    pub demo_mode: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_language: "es".into(),
            transcription_languages: vec!["es".into()],
            demo_mode: true,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> AppResult<()> {
        if !SUPPORTED_LANGUAGES.contains(&self.ui_language.as_str()) {
            return Err(AppError::Validation(format!(
                "idioma de interfaz no soportado: {}",
                self.ui_language
            )));
        }
        if self.transcription_languages.is_empty() {
            return Err(AppError::Validation(
                "indica al menos un idioma de transcripción".into(),
            ));
        }
        for l in &self.transcription_languages {
            if !SUPPORTED_LANGUAGES.contains(&l.as_str()) {
                return Err(AppError::Validation(format!(
                    "idioma de transcripción no soportado: {l}"
                )));
            }
        }
        Ok(())
    }

    /// Representación clave/valor para persistir.
    pub fn to_pairs(&self) -> Vec<(&'static str, String)> {
        vec![
            (KEY_UI_LANGUAGE, self.ui_language.clone()),
            (
                KEY_TRANSCRIPTION_LANGUAGES,
                self.transcription_languages.join(","),
            ),
            (KEY_DEMO_MODE, self.demo_mode.to_string()),
        ]
    }

    /// Construye los ajustes desde pares guardados; las claves ausentes o inválidas usan el valor por defecto.
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut s = Settings::default();
        for (k, v) in pairs {
            match k {
                KEY_UI_LANGUAGE if SUPPORTED_LANGUAGES.contains(&v) => {
                    s.ui_language = v.to_string()
                }
                KEY_TRANSCRIPTION_LANGUAGES => {
                    let langs: Vec<String> = v
                        .split(',')
                        .map(str::trim)
                        .filter(|l| SUPPORTED_LANGUAGES.contains(l))
                        .map(String::from)
                        .collect();
                    if !langs.is_empty() {
                        s.transcription_languages = langs;
                    }
                }
                KEY_DEMO_MODE => {
                    if let Ok(b) = v.parse() {
                        s.demo_mode = b;
                    }
                }
                _ => {}
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        Settings::default().validate().unwrap();
    }

    #[test]
    fn rejects_unknown_language() {
        let s = Settings {
            ui_language: "fr".into(),
            ..Default::default()
        };
        assert!(matches!(s.validate(), Err(AppError::Validation(_))));
        let s = Settings {
            transcription_languages: vec![],
            ..Default::default()
        };
        assert!(s.validate().is_err());
    }

    #[test]
    fn pairs_roundtrip() {
        let s = Settings {
            ui_language: "en".into(),
            transcription_languages: vec!["es".into(), "en".into()],
            demo_mode: false,
        };
        let pairs = s.to_pairs();
        let back = Settings::from_pairs(pairs.iter().map(|(k, v)| (*k, v.as_str())));
        assert_eq!(back, s);
    }

    #[test]
    fn invalid_stored_values_fall_back_to_defaults() {
        let s = Settings::from_pairs([
            (KEY_UI_LANGUAGE, "xx"),
            (KEY_DEMO_MODE, "quizás"),
            ("otra", "1"),
        ]);
        assert_eq!(s, Settings::default());
    }
}
