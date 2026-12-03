//! Teleprompter: modos, acciones, estado publicado, preferencias de pantalla y atajos.

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const MIN_WPM: u32 = 80;
pub const MAX_WPM: u32 = 220;
pub const DEFAULT_WPM: u32 = 140;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeleprompterMode {
    /// El lector avanza con teclado, ratón o atajos.
    Manual,
    /// Avance automático a `wpm` palabras por minuto.
    Timed,
    /// El cursor sigue la voz del micrófono (fase 5).
    Voice,
}

/// Acciones de control (SPEC §6: pausar, reanudar, cambiar de modo, reposicionar…).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum TeleprompterAction {
    Start,
    Pause,
    Resume,
    /// Pausa si está en marcha; si no, reanuda.
    Toggle,
    Restart,
    NextSection,
    PrevSection,
    /// Avance o retroceso manual de `delta` palabras.
    Step {
        delta: i64,
    },
    Seek {
        section: usize,
        word: usize,
    },
    SetMode {
        mode: TeleprompterMode,
    },
    SetWpm {
        wpm: u32,
    },
    /// Modo voz: buscar la posición en todo el guion con lo próximo que se diga.
    Resync,
}

/// Estado publicado en `script_position_changed`. Con `playing` y modo temporizado, la interfaz
/// interpola la posición con su propio reloj monotónico a partir de estos valores.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeleprompterState {
    pub script_id: String,
    pub revision: i64,
    pub mode: TeleprompterMode,
    pub wpm: u32,
    pub playing: bool,
    /// Sección e índice de palabra dentro de la sección.
    pub section: usize,
    pub word: usize,
    /// Posición global (con fracción) y total de palabras.
    pub position: f64,
    pub total_words: usize,
    /// Cronómetro: tiempo en marcha acumulado.
    pub elapsed_ms: u64,
    /// Estimación con la velocidad configurada.
    pub remaining_ms: u64,
    pub target_ms: Option<u64>,
    /// Confianza del seguimiento (solo en modo voz, fase 5).
    pub confidence: Option<f32>,
    /// Modo voz: hay una captura en marcha que puede mover el cursor.
    pub listening: bool,
    /// Modo voz: buscando la posición en todo el guion (resincronización o fallos repetidos).
    pub searching: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    Dark,
    Light,
}

/// Preferencias de la ventana del teleprompter (SPEC §5.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayPrefs {
    /// Tamaño de letra en px.
    pub font_size: u32,
    /// Ancho del texto en % de la ventana.
    pub width_pct: u32,
    pub line_height: f32,
    /// Opacidad del fondo (0,3–1).
    pub opacity: f32,
    pub theme: Theme,
    /// Altura de la línea de lectura en % desde arriba.
    pub reading_line_pct: u32,
    /// Texto invertido horizontalmente (para cristales de teleprompter).
    pub mirror: bool,
    pub always_on_top: bool,
}

impl Default for DisplayPrefs {
    fn default() -> Self {
        Self {
            font_size: 40,
            width_pct: 80,
            line_height: 1.5,
            opacity: 1.0,
            theme: Theme::Dark,
            reading_line_pct: 35,
            mirror: false,
            always_on_top: false,
        }
    }
}

impl DisplayPrefs {
    pub fn validate(&self) -> AppResult<()> {
        let ok = (16..=120).contains(&self.font_size)
            && (30..=100).contains(&self.width_pct)
            && (1.0..=2.5).contains(&self.line_height)
            && (0.3..=1.0).contains(&self.opacity)
            && (10..=70).contains(&self.reading_line_pct);
        if ok {
            Ok(())
        } else {
            Err(AppError::Validation(
                "preferencias del teleprompter fuera de rango".into(),
            ))
        }
    }
}

/// Acción que dispara un atajo global.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutAction {
    /// Mostrar u ocultar el teleprompter.
    Show,
    /// Pausar o reanudar.
    Toggle,
    NextSection,
    PrevSection,
    /// Retomar la lectura.
    Resume,
    /// Mostrar u ocultar el asistente de preguntas.
    ShowAssistant,
}

impl ShortcutAction {
    pub const ALL: [ShortcutAction; 6] = [
        ShortcutAction::Show,
        ShortcutAction::Toggle,
        ShortcutAction::NextSection,
        ShortcutAction::PrevSection,
        ShortcutAction::Resume,
        ShortcutAction::ShowAssistant,
    ];

    /// Los atajos de control solo se registran con el teleprompter abierto, para no quitar a
    /// otras apps combinaciones habituales (p. ej. Ctrl+Shift+flechas selecciona palabras).
    pub fn needs_teleprompter(&self) -> bool {
        !matches!(self, ShortcutAction::Show | ShortcutAction::ShowAssistant)
    }
}

/// Atajos globales configurables (SPEC §8). Formato del plugin: `ctrl+shift+KeyT`, `ctrl+shift+ArrowRight`…
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShortcutConfig {
    pub enabled: bool,
    pub bindings: Vec<ShortcutBinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShortcutBinding {
    pub action: ShortcutAction,
    pub accelerator: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        let b = |action, accelerator: &str| ShortcutBinding {
            action,
            accelerator: accelerator.into(),
        };
        Self {
            enabled: true,
            bindings: vec![
                b(ShortcutAction::Show, "ctrl+shift+KeyT"),
                b(ShortcutAction::Toggle, "ctrl+shift+KeyP"),
                b(ShortcutAction::NextSection, "ctrl+shift+ArrowRight"),
                b(ShortcutAction::PrevSection, "ctrl+shift+ArrowLeft"),
                b(ShortcutAction::Resume, "ctrl+shift+KeyR"),
                b(ShortcutAction::ShowAssistant, "ctrl+shift+KeyA"),
            ],
        }
    }
}

impl ShortcutConfig {
    /// Añade las acciones que falten (configuraciones guardadas por versiones anteriores) con su
    /// combinación por defecto, o sin combinación si esa ya está en uso.
    pub fn with_missing_defaults(mut self) -> Self {
        for d in Self::default().bindings {
            if self.bindings.iter().any(|b| b.action == d.action) {
                continue;
            }
            let taken = self
                .bindings
                .iter()
                .any(|b| b.accelerator.eq_ignore_ascii_case(&d.accelerator));
            self.bindings.push(ShortcutBinding {
                action: d.action,
                accelerator: if taken { String::new() } else { d.accelerator },
            });
        }
        self
    }

    /// Una combinación por acción y sin repetir combinaciones.
    pub fn validate(&self) -> AppResult<()> {
        let mut actions = std::collections::HashSet::new();
        let mut accels = std::collections::HashSet::new();
        for b in &self.bindings {
            if b.accelerator.trim().is_empty() {
                continue; // sin atajo para esta acción
            }
            if !actions.insert(b.action) {
                return Err(AppError::Validation("una acción tiene dos atajos".into()));
            }
            if !accels.insert(b.accelerator.to_lowercase()) {
                return Err(AppError::Validation(format!(
                    "el atajo {} está repetido",
                    b.accelerator
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_prefs_ranges() {
        assert!(DisplayPrefs::default().validate().is_ok());
        let bad = DisplayPrefs {
            font_size: 8,
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        let bad = DisplayPrefs {
            opacity: 0.1,
            ..Default::default()
        };
        assert!(bad.validate().is_err());
    }

    #[test]
    fn shortcuts_default_and_duplicates() {
        let c = ShortcutConfig::default();
        assert!(c.validate().is_ok());
        assert_eq!(c.bindings.len(), ShortcutAction::ALL.len());
        let old = ShortcutConfig {
            enabled: true,
            bindings: vec![ShortcutBinding {
                action: ShortcutAction::Show,
                accelerator: "ctrl+shift+KeyA".into(),
            }],
        }
        .with_missing_defaults();
        assert_eq!(old.bindings.len(), ShortcutAction::ALL.len());
        let assistant = old
            .bindings
            .iter()
            .find(|b| b.action == ShortcutAction::ShowAssistant)
            .unwrap();
        assert_eq!(
            assistant.accelerator, "",
            "combinación ocupada: queda sin atajo"
        );
        assert!(old.validate().is_ok());
        let mut dup = c.clone();
        dup.bindings[1].accelerator = "CTRL+shift+KeyT".into();
        assert!(dup.validate().is_err());
        let mut empty = c.clone();
        empty.bindings[1].accelerator = String::new();
        assert!(
            empty.validate().is_ok(),
            "una acción puede quedar sin atajo"
        );
    }

    #[test]
    fn actions_deserialize_with_tag() {
        let a: TeleprompterAction =
            serde_json::from_str(r#"{"action":"seek","section":1,"word":4}"#).unwrap();
        assert_eq!(
            a,
            TeleprompterAction::Seek {
                section: 1,
                word: 4
            }
        );
        let a: TeleprompterAction =
            serde_json::from_str(r#"{"action":"set_mode","mode":"timed"}"#).unwrap();
        assert_eq!(
            a,
            TeleprompterAction::SetMode {
                mode: TeleprompterMode::Timed
            }
        );
    }
}
