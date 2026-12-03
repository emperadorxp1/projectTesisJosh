//! Meeting Copilot — backend Rust.
//!
//! Capas: `domain` (entidades, contratos, puertos) → `application` (casos de uso) →
//! `infrastructure` (adaptadores) → `commands` (frontera IPC con React).
//! `audio` contiene primitivas puras (cola, nivel, conversión) compartidas por las capas.

pub mod application;
pub mod assistant_commands;
pub mod audio;
pub mod commands;
pub mod domain;
pub mod error;
pub mod hybrid_commands;
pub mod infrastructure;
pub mod logging;
pub mod privacy_commands;
pub mod shortcuts;
pub mod state;
pub mod teleprompter_commands;
pub mod windows;

use std::sync::{Arc, Mutex};

use std::time::Duration;

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

use crate::application::assistant::service::AssistantService;
use crate::application::capture_controller::CaptureController;
use crate::application::capture_session::SessionOptions;
use crate::application::hybrid::service::{HybridFeed, HybridService};
use crate::application::teleprompter_service::TeleprompterService;
use crate::domain::assistant::AssistantPrefs;
use crate::domain::hybrid::HybridPrefs;
use crate::domain::teleprompter::{DisplayPrefs, ShortcutConfig};
use crate::infrastructure::audio::SystemAudioBackend;
use crate::infrastructure::persistence::{self, ScriptStore, SettingsStore};
use crate::infrastructure::secrets::KeyringSecretStore;
use crate::infrastructure::tauri_sink::TauriEventSink;
use crate::shortcuts::ShortcutRegistry;
use crate::state::AppState;
use crate::teleprompter_commands::{KEY_DISPLAY, KEY_SHORTCUTS};

/// Lee una preferencia en JSON; si falta o no es válida, usa el valor por defecto.
fn load_json<T: serde::de::DeserializeOwned + Default>(settings: &SettingsStore, key: &str) -> T {
    tauri::async_runtime::block_on(settings.get_raw(key))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    let log_path = logging::init(logging::log_dir(&context.config().identifier).as_deref());
    tracing::info!(archivo = log_path.is_some(), "registro iniciado");
    let app = tauri::Builder::default()
        .setup(move |app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("meeting-copilot.db");
            let pool = tauri::async_runtime::block_on(persistence::open(&db_path))?;
            tracing::info!("base de datos lista");
            let settings = SettingsStore::new(pool.clone());
            let display: DisplayPrefs = load_json(&settings, KEY_DISPLAY);
            let display = if display.validate().is_ok() {
                display
            } else {
                DisplayPrefs::default()
            };
            let shortcut_config: ShortcutConfig =
                load_json::<ShortcutConfig>(&settings, KEY_SHORTCUTS).with_missing_defaults();
            let assistant_prefs: AssistantPrefs =
                load_json(&settings, assistant_commands::KEY_ASSISTANT);
            let teleprompter = Arc::new(TeleprompterService::new(Arc::new(TauriEventSink::new(
                app.handle().clone(),
            ))));
            let hybrid = Arc::new(HybridService::new(
                Arc::new(TauriEventSink::new(app.handle().clone())),
                teleprompter.clone(),
            ));
            let hybrid_prefs: HybridPrefs = load_json(&settings, hybrid_commands::KEY_HYBRID);
            hybrid.set_auto_pause(hybrid_prefs.auto_pause);
            // Las preguntas y respuestas del asistente llegan también a la sesión híbrida.
            let assistant = Arc::new(AssistantService::new(Arc::new(HybridFeed::new(
                Arc::new(TauriEventSink::new(app.handle().clone())),
                hybrid.clone(),
            ))));
            hybrid.set_assistant(&assistant);
            if assistant_prefs.validate().is_ok() {
                assistant.set_prefs(assistant_prefs);
            }
            app.manage(AppState {
                settings,
                scripts: ScriptStore::new(pool),
                secrets: Arc::new(KeyringSecretStore),
                demo: Mutex::new(None),
                capture: Arc::new(CaptureController::new(
                    Arc::new(SystemAudioBackend),
                    SessionOptions::default(),
                )),
                teleprompter,
                display: Mutex::new(display),
                shortcut_config: Mutex::new(shortcut_config),
                shortcuts: ShortcutRegistry::default(),
                voice_session: Mutex::new(None),
                assistant,
                hybrid,
                hybrid_session: Mutex::new(None),
                paths: privacy_commands::DataPaths {
                    database: db_path.clone(),
                    log_file: log_path.clone(),
                },
            });

            // Atajos globales, registrados solo desde Rust.
            app.handle().plugin(
                tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(|app, shortcut, event| {
                        if event.state() == ShortcutState::Pressed
                            && let Some(action) =
                                app.state::<AppState>().shortcuts.action_for(shortcut)
                        {
                            teleprompter_commands::dispatch_shortcut(app, action);
                        }
                    })
                    .build(),
            )?;
            teleprompter_commands::refresh_shortcuts(app.handle());

            // Detecta el final del guion en modo temporizado (el avance no depende de esto).
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("teleprompter-tick".into())
                .spawn(move || {
                    loop {
                        std::thread::sleep(Duration::from_millis(250));
                        let state = handle.state::<AppState>();
                        if let Some(save) = state.teleprompter.tick() {
                            let settings = state.settings.clone();
                            tauri::async_runtime::spawn(async move {
                                teleprompter_commands::persist_position(&settings, save).await;
                            });
                        }
                    }
                })?;

            // QA de sesiones largas: CPU y memoria del proceso cada minuto mientras se captura.
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("resource-monitor".into())
                .spawn(move || {
                    let Some(mut monitor) = crate::infrastructure::resources::ProcessMonitor::new()
                    else {
                        return;
                    };
                    loop {
                        std::thread::sleep(Duration::from_secs(60));
                        let capturing = handle.state::<AppState>().capture.is_running();
                        if let Some(s) = monitor.sample()
                            && capturing
                        {
                            tracing::info!(
                                cpu_pct = format!("{:.1}", s.cpu_pct),
                                ram_mib = format!("{:.0}", s.rss_mib),
                                "recursos del proceso"
                            );
                        }
                    }
                })?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Al cerrar el teleprompter, se liberan los atajos de control.
            if window.label() == windows::TELEPROMPTER && matches!(event, WindowEvent::Destroyed) {
                teleprompter_commands::refresh_shortcuts_with(window.app_handle(), false);
                // Cerrar el teleprompter apaga el micrófono del modo voz.
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    teleprompter_commands::leave_voice_mode(&app).await;
                    // Y termina la exposición con preguntas.
                    hybrid_commands::end_hybrid(&app.state::<AppState>()).await;
                });
            }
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
            teleprompter_commands::list_scripts,
            teleprompter_commands::get_script,
            teleprompter_commands::save_script,
            teleprompter_commands::delete_script,
            teleprompter_commands::open_teleprompter,
            teleprompter_commands::get_teleprompter_view,
            teleprompter_commands::teleprompter_control,
            teleprompter_commands::get_teleprompter_display,
            teleprompter_commands::save_teleprompter_display,
            teleprompter_commands::get_shortcuts,
            teleprompter_commands::save_shortcuts,
            teleprompter_commands::start_voice_mode,
            assistant_commands::get_assistant_status,
            assistant_commands::get_assistant_prefs,
            assistant_commands::save_assistant_prefs,
            assistant_commands::open_assistant,
            assistant_commands::ask_question,
            assistant_commands::retry_answer,
            assistant_commands::cancel_answer,
            assistant_commands::clear_assistant,
            hybrid_commands::start_hybrid,
            hybrid_commands::stop_hybrid,
            hybrid_commands::hybrid_control,
            hybrid_commands::get_hybrid_state,
            hybrid_commands::get_hybrid_prefs,
            hybrid_commands::save_hybrid_prefs,
            privacy_commands::get_privacy_info,
            privacy_commands::delete_all_data,
        ])
        .build(context)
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
