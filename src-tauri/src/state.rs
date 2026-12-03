//! Estado compartido de la aplicación, gestionado por Tauri.

use std::sync::{Arc, Mutex};

use crate::application::assistant::service::AssistantService;
use crate::application::capture_controller::CaptureController;
use crate::application::demo_session::DemoSession;
use crate::application::hybrid::service::HybridService;
use crate::application::teleprompter_service::TeleprompterService;
use crate::domain::ports::SecretStore;
use crate::domain::teleprompter::{DisplayPrefs, ShortcutConfig};
use crate::infrastructure::persistence::{ScriptStore, SettingsStore};
use crate::shortcuts::ShortcutRegistry;

pub struct AppState {
    pub settings: SettingsStore,
    pub scripts: ScriptStore,
    pub secrets: Arc<dyn SecretStore>,
    /// Sesión de demo activa (como máximo una).
    pub demo: Mutex<Option<DemoSession>>,
    /// Captura de audio real (como máximo una; excluyente con la demo).
    pub capture: Arc<CaptureController>,
    /// Teleprompter: un guion abierto a la vez, estado canónico.
    pub teleprompter: Arc<TeleprompterService>,
    pub display: Mutex<DisplayPrefs>,
    pub shortcut_config: Mutex<ShortcutConfig>,
    pub shortcuts: ShortcutRegistry,
    /// Captura iniciada por el modo voz (se detiene al salir de él o al cerrar el teleprompter).
    pub voice_session: Mutex<Option<String>>,
    /// Asistente de preguntas (contexto e historial solo en memoria).
    pub assistant: Arc<AssistantService>,
    /// Modo híbrido: exposición con preguntas remotas.
    pub hybrid: Arc<HybridService>,
    /// Captura iniciada por el modo híbrido.
    pub hybrid_session: Mutex<Option<String>>,
    /// Dónde están los datos locales (para Ajustes → Privacidad).
    pub paths: crate::privacy_commands::DataPaths,
}
