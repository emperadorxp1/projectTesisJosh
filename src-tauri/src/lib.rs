//! Meeting Copilot — backend Rust.
//!
//! Capas: `domain` (entidades, contratos, puertos) → `application` (casos de uso) →
//! `infrastructure` (adaptadores) → `commands` (frontera IPC con React).

pub mod application;
pub mod audio;
pub mod commands;
pub mod domain;
pub mod error;
pub mod infrastructure;
pub mod logging;
pub mod state;

use std::sync::{Arc, Mutex};

use tauri::Manager;

use crate::infrastructure::persistence::{self, SettingsStore};
use crate::infrastructure::secrets::KeyringSecretStore;
use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    tauri::Builder::default()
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
        ])
        .run(tauri::generate_context!())
        .expect("error al ejecutar la aplicación");
}
