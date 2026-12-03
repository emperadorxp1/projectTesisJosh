//! Comandos IPC del asistente de preguntas (SPEC §6). La clave de OpenAI se lee aquí y solo la
//! usa el adaptador; la interfaz nunca la recibe.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::commands::blocking;
use crate::domain::assistant::AssistantPrefs;
use crate::domain::ports::{LanguageModel, Provider};
use crate::error::{AppError, AppResult};
use crate::infrastructure::llm::openai::OpenAiLanguageModel;
use crate::state::AppState;
use crate::windows;

pub const KEY_ASSISTANT: &str = "assistant.prefs";

#[derive(Debug, Clone, Serialize)]
pub struct AssistantStatus {
    /// Hay IA disponible (modo demo desactivado y clave guardada).
    pub available: bool,
    pub reason: Option<String>,
}

/// Configura el modelo de lenguaje según el modo demo y la clave guardada.
pub(crate) async fn refresh_llm(state: &AppState) -> AppResult<AssistantStatus> {
    let settings = state.settings.load().await?;
    if settings.demo_mode {
        state.assistant.set_llm(None);
        return Ok(AssistantStatus {
            available: false,
            reason: Some("modo demo activo: desactívalo en Ajustes para usar la IA".into()),
        });
    }
    let secrets = state.secrets.clone();
    let Some(key) = blocking(move || secrets.get(Provider::OpenAi)).await? else {
        state.assistant.set_llm(None);
        return Ok(AssistantStatus {
            available: false,
            reason: Some("guarda la clave de OpenAI en Ajustes".into()),
        });
    };
    let llm = OpenAiLanguageModel::new(key).map_err(|e| AppError::Internal(e.message))?;
    state
        .assistant
        .set_llm(Some(Arc::new(llm) as Arc<dyn LanguageModel>));
    Ok(AssistantStatus {
        available: true,
        reason: None,
    })
}

#[tauri::command]
pub async fn get_assistant_status(state: State<'_, AppState>) -> AppResult<AssistantStatus> {
    refresh_llm(&state).await
}

#[tauri::command]
pub fn get_assistant_prefs(state: State<'_, AppState>) -> AssistantPrefs {
    state.assistant.prefs()
}

#[tauri::command]
pub async fn save_assistant_prefs(
    state: State<'_, AppState>,
    prefs: AssistantPrefs,
) -> AppResult<AssistantPrefs> {
    prefs.validate()?;
    let json = serde_json::to_string(&prefs).map_err(|e| AppError::Internal(e.to_string()))?;
    state.settings.set_raw(KEY_ASSISTANT, &json).await?;
    state.assistant.set_prefs(prefs.clone());
    tracing::info!("preferencias del asistente guardadas");
    Ok(prefs)
}

/// Async a propósito: en Windows, crear una ventana desde un comando síncrono (hilo principal)
/// bloquea la aplicación (la ventana nueva queda en blanco).
#[tauri::command]
pub async fn open_assistant(app: AppHandle) -> AppResult<()> {
    windows::show_assistant(&app)
}

/// Pregunta manual (escrita o seleccionada de la transcripción). Devuelve su `question_id`.
#[tauri::command]
pub async fn ask_question(state: State<'_, AppState>, text: String) -> AppResult<u64> {
    refresh_llm(&state).await?;
    state.assistant.ask(&text)
}

#[tauri::command]
pub async fn retry_answer(state: State<'_, AppState>, question_id: u64) -> AppResult<()> {
    refresh_llm(&state).await?;
    state.assistant.retry(question_id)
}

#[tauri::command]
pub fn cancel_answer(state: State<'_, AppState>, question_id: u64) {
    state.assistant.cancel(question_id);
}

/// Borra el contexto y el historial temporal del asistente.
#[tauri::command]
pub fn clear_assistant(state: State<'_, AppState>) {
    state.assistant.clear();
}
