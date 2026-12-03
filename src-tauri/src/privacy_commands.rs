//! Privacidad (SPEC §7, D-032): qué datos salen al proveedor, dónde se guardan los locales y
//! «Borrar todos mis datos». No hay historial de reuniones: nada de la reunión se persiste.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::assistant_commands::install_llm;
use crate::commands::blocking;
use crate::domain::assistant::AssistantPrefs;
use crate::domain::hybrid::HybridPrefs;
use crate::domain::ports::Provider;
use crate::domain::teleprompter::{DisplayPrefs, ShortcutConfig};
use crate::error::{AppError, AppResult};
use crate::hybrid_commands::end_hybrid;
use crate::infrastructure::transcription::openai::DEFAULT_MODEL as TRANSCRIBE_MODEL;
use crate::state::AppState;
use crate::teleprompter_commands::refresh_shortcuts;

/// Texto que hay que escribir para confirmar el borrado.
pub const DELETE_CONFIRMATION: &str = "BORRAR";

/// Rutas de los datos locales (se muestran en Ajustes → Privacidad).
#[derive(Debug, Clone, Serialize)]
pub struct DataPaths {
    pub database: PathBuf,
    pub log_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrivacyInfo {
    pub provider: &'static str,
    pub transcription_model: &'static str,
    pub classify_model: String,
    pub answer_model: String,
    pub demo_mode: bool,
    pub has_key: bool,
    pub paths: DataPaths,
}

#[tauri::command]
pub async fn get_privacy_info(state: State<'_, AppState>) -> AppResult<PrivacyInfo> {
    let settings = state.settings.load().await?;
    let prefs = state.assistant.prefs();
    let secrets = state.secrets.clone();
    let has_key = blocking(move || secrets.get(Provider::OpenAi))
        .await?
        .is_some();
    Ok(PrivacyInfo {
        provider: "OpenAI",
        transcription_model: TRANSCRIBE_MODEL,
        classify_model: prefs.classify_model,
        answer_model: prefs.answer_model,
        demo_mode: settings.demo_mode,
        has_key,
        paths: state.paths.clone(),
    })
}

/// Detiene todo y borra guiones, ajustes, posiciones, la clave de OpenAI y la memoria del
/// asistente. Exige escribir `BORRAR` (confirmación explícita, además de la de la interfaz).
#[tauri::command]
pub async fn delete_all_data(
    app: AppHandle,
    state: State<'_, AppState>,
    confirmation: String,
) -> AppResult<()> {
    if confirmation.trim() != DELETE_CONFIRMATION {
        return Err(AppError::Validation(format!(
            "escribe {DELETE_CONFIRMATION} para confirmar"
        )));
    }
    // Primero se para todo lo que captura o usa los datos.
    end_hybrid(&state).await;
    let capture = state.capture.clone();
    blocking(move || {
        capture.shutdown();
        Ok(())
    })
    .await?;
    if let Ok(mut v) = state.voice_session.lock() {
        *v = None;
    }
    state.teleprompter.close(None);
    state.assistant.clear();

    state.scripts.delete_all().await?;
    state.settings.clear().await?;
    let secrets = state.secrets.clone();
    let assistant = state.assistant.clone();
    blocking(move || {
        secrets.delete(Provider::OpenAi)?;
        install_llm(&assistant, None)
    })
    .await?;

    // Preferencias en memoria de vuelta a los valores por defecto.
    state.assistant.set_prefs(AssistantPrefs::default());
    state
        .hybrid
        .set_auto_pause(HybridPrefs::default().auto_pause);
    if let Ok(mut d) = state.display.lock() {
        *d = DisplayPrefs::default();
    }
    if let Ok(mut s) = state.shortcut_config.lock() {
        *s = ShortcutConfig::default();
    }
    refresh_shortcuts(&app);
    tracing::info!("datos del usuario borrados");
    Ok(())
}
