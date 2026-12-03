//! Atajos globales configurables (SPEC §8) con `tauri-plugin-global-shortcut`, solo desde Rust.
//!
//! "Mostrar teleprompter" está siempre activo (si los atajos están habilitados). Los de control
//! solo se registran con el teleprompter abierto, para no quitar combinaciones habituales a otras
//! apps mientras no se usa. Si una combinación ya está ocupada, se informa y la app sigue.

use std::sync::Mutex;

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::domain::teleprompter::{ShortcutAction, ShortcutConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutState {
    Active,
    /// Atajos deshabilitados o acción sin combinación.
    Disabled,
    /// Se activará al abrir el teleprompter.
    Waiting,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShortcutStatus {
    pub action: ShortcutAction,
    pub accelerator: String,
    pub state: ShortcutState,
    pub message: Option<String>,
    /// Usos conocidos de la misma combinación en apps de reuniones (avisos, no bloquean).
    pub conflicts: Vec<String>,
}

/// Combinaciones que usan Zoom y Teams en Windows, según su documentación oficial (D-032):
/// Zoom KB0067050 «Hot keys and keyboard shortcuts» y Microsoft «Keyboard shortcuts for Microsoft
/// Teams». Un atajo global de esta app tiene prioridad mientras está registrado.
const KNOWN_CONFLICTS: &[(&str, &str)] = &[
    ("ctrl+shift+KeyT", "Teams: fijar una ventana encima"),
    (
        "ctrl+shift+KeyT",
        "Zoom: transferir una llamada (Zoom Phone)",
    ),
    (
        "ctrl+shift+KeyA",
        "Teams: aceptar una videollamada o una pantalla compartida",
    ),
    (
        "ctrl+shift+KeyA",
        "Zoom: aceptar una llamada entrante (Zoom Phone)",
    ),
    (
        "ctrl+shift+KeyR",
        "Teams: abrir el chat de la reunión desde la notificación",
    ),
];

/// Usos conocidos de una combinación en Zoom o Teams.
pub fn known_conflicts(shortcut: &Shortcut) -> Vec<String> {
    KNOWN_CONFLICTS
        .iter()
        .filter(|(accel, _)| parse(accel).as_ref() == Some(shortcut))
        .map(|(_, what)| (*what).to_string())
        .collect()
}

/// Comprueba que una combinación tiene el formato del plugin (p. ej. `ctrl+shift+KeyT`).
pub fn parse(accelerator: &str) -> Option<Shortcut> {
    accelerator.trim().parse::<Shortcut>().ok()
}

#[derive(Default)]
pub struct ShortcutRegistry {
    registered: Mutex<Vec<(Shortcut, ShortcutAction)>>,
    status: Mutex<Vec<ShortcutStatus>>,
}

impl ShortcutRegistry {
    pub fn action_for(&self, shortcut: &Shortcut) -> Option<ShortcutAction> {
        self.registered
            .lock()
            .ok()?
            .iter()
            .find(|(s, _)| s == shortcut)
            .map(|(_, a)| *a)
    }

    pub fn status(&self) -> Vec<ShortcutStatus> {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Sustituye los atajos registrados según la configuración y si el teleprompter está abierto.
    pub fn apply(
        &self,
        app: &AppHandle,
        config: &ShortcutConfig,
        teleprompter_open: bool,
    ) -> Vec<ShortcutStatus> {
        let gs = app.global_shortcut();
        let Ok(mut registered) = self.registered.lock() else {
            return Vec::new();
        };
        for (s, _) in registered.drain(..) {
            let _ = gs.unregister(s);
        }
        let mut out = Vec::new();
        for b in &config.bindings {
            let conflicts = parse(&b.accelerator)
                .map(|s| known_conflicts(&s))
                .unwrap_or_default();
            let status = |state, message: Option<&str>| ShortcutStatus {
                action: b.action,
                accelerator: b.accelerator.clone(),
                state,
                message: message.map(String::from),
                conflicts: conflicts.clone(),
            };
            if b.accelerator.trim().is_empty() || !config.enabled {
                out.push(status(ShortcutState::Disabled, None));
                continue;
            }
            let Some(shortcut) = parse(&b.accelerator) else {
                out.push(status(ShortcutState::Error, Some("combinación no válida")));
                continue;
            };
            if b.action.needs_teleprompter() && !teleprompter_open {
                out.push(status(ShortcutState::Waiting, None));
                continue;
            }
            match gs.register(shortcut) {
                Ok(()) => {
                    registered.push((shortcut, b.action));
                    out.push(status(ShortcutState::Active, None));
                }
                Err(e) => {
                    tracing::warn!(accelerator = %b.accelerator, "no se pudo registrar el atajo: {e}");
                    out.push(status(
                        ShortcutState::Error,
                        Some("no se pudo registrar: puede que otra aplicación lo use"),
                    ));
                }
            }
        }
        if let Ok(mut s) = self.status.lock() {
            *s = out.clone();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_accelerators_parse() {
        for b in ShortcutConfig::default().bindings {
            assert!(parse(&b.accelerator).is_some(), "{}", b.accelerator);
        }
        assert!(parse("ctrl+shift+NoExiste").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn known_conflicts_with_meeting_apps() {
        let a = parse("ctrl+shift+KeyA").unwrap();
        let c = known_conflicts(&a);
        assert_eq!(c.len(), 2);
        assert!(c.iter().any(|s| s.starts_with("Teams")));
        // Mismo atajo escrito de otra forma.
        assert_eq!(known_conflicts(&parse("shift+ctrl+KeyA").unwrap()).len(), 2);
        assert_eq!(known_conflicts(&parse("ctrl+shift+KeyR").unwrap()).len(), 1);
        assert!(known_conflicts(&parse("ctrl+shift+KeyP").unwrap()).is_empty());
        assert!(known_conflicts(&parse("ctrl+shift+ArrowRight").unwrap()).is_empty());
        for (accel, _) in KNOWN_CONFLICTS {
            assert!(parse(accel).is_some(), "{accel}");
        }
    }
}
