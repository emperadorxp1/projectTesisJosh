//! Estado compartido de la aplicación, gestionado por Tauri.

use std::sync::{Arc, Mutex};

use crate::application::demo_session::DemoSession;
use crate::domain::ports::SecretStore;
use crate::infrastructure::persistence::SettingsStore;

pub struct AppState {
    pub settings: SettingsStore,
    pub secrets: Arc<dyn SecretStore>,
    /// Sesión de demo activa (como máximo una).
    pub demo: Mutex<Option<DemoSession>>,
}
