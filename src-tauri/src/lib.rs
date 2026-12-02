//! Meeting Copilot — backend Rust.
//!
//! Capas: `domain` (entidades, contratos, puertos) → `application` (casos de uso) →
//! `infrastructure` (adaptadores) → `commands` (frontera IPC con React).
//! `audio` contiene primitivas puras (cola, nivel, conversión) compartidas por las capas.

pub mod application;
pub mod audio;
pub mod commands;
pub mod domain;
pub mod error;
pub mod infrastructure;
pub mod logging;
pub mod state;

use std::sync::{Arc, Mutex};

use tauri::{Manager, RunEvent};

use crate::application::capture_controller::CaptureController;
use crate::application::capture_session::SessionOptions;
use crate::infrastructure::audio::SystemAudioBackend;
use crate::infrastructure::persistence::{self, SettingsStore};
use crate::infrastructure::secrets::KeyringSecretStore;
use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    let app = tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("meeting-copilot.db");
            let pool = tauri::async_runtime::block_on(persistence::open(&db_path))?;
            tracing::info!("base de datos lista");
            app.manage(AppState {
                settings: SettingsStore::new(pool),
                secrets: Arc::new(KeyringSecretStore),
                demo: Mutex::new(None),
                capture: Arc::new(CaptureController::new(
                    Arc::new(SystemAudioBackend),
                    SessionOptions::default(),
                )),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_settings,
            commands::update_settings,
            commands::set_provider_secret,
            commands::has_provider_secret,
            commands::delete_provider_secret,
            commands::start_demo,
            commands::stop_demo,
            commands::list_audio_devices,
            commands::list_audio_apps,
            commands::start_session,
            commands::stop_session,
            commands::set_capture_paused,
        ])
        .build(tauri::generate_context!())
        .expect("error al iniciar la aplicación");

    app.run(|handle, event| {
        // Al salir, liberar micrófono y loopback aunque haya una captura en curso.
        if let RunEvent::Exit = event
            && let Some(state) = handle.try_state::<AppState>()
        {
            state.capture.shutdown();
        }
    });
}
