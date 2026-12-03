//! Comandos IPC del asistente de preguntas (SPEC §6). La clave de OpenAI se lee aquí y solo la
//! usa el adaptador; la interfaz nunca la recibe.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::application::assistant::service::AssistantService;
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

fn key_fingerprint(key: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}

/// Huella de la clave con la que se creó el cliente actual (para no recrearlo en cada llamada).
static INSTALLED: Mutex<Option<u64>> = Mutex::new(None);

/// Instala (o quita) el cliente de OpenAI. Debe llamarse fuera de un contexto async: el cliente
/// HTTP bloqueante crea y destruye su propio runtime, y tokio no permite hacerlo dentro de otro
/// (la app se caía al iniciar la captura).
pub(crate) fn install_llm(assistant: &AssistantService, key: Option<String>) -> AppResult<()> {
    let mut installed = INSTALLED.lock().unwrap_or_else(|p| p.into_inner());
    let fingerprint = key.as_deref().map(key_fingerprint);
    if fingerprint.is_some() && *installed == fingerprint && assistant.has_llm() {
        return Ok(());
    }
    let llm = match key {
        Some(key) => Some(Arc::new(
            OpenAiLanguageModel::new(key).map_err(|e| AppError::Internal(e.message))?,
        ) as Arc<dyn LanguageModel>),
        None => None,
    };
    // El cliente anterior se suelta aquí, también fuera del contexto async.
    assistant.set_llm(llm);
    *installed = fingerprint;
    Ok(())
}

/// Configura el modelo de lenguaje según el modo demo y la clave guardada.
pub(crate) async fn refresh_llm(state: &AppState) -> AppResult<AssistantStatus> {
    let settings = state.settings.load().await?;
    let secrets = state.secrets.clone();
    let assistant = state.assistant.clone();
    let demo = settings.demo_mode;
    let has_key = blocking(move || {
        let key = if demo {
            None
        } else {
            secrets.get(Provider::OpenAi)?
        };
        let has_key = key.is_some();
        install_llm(&assistant, key)?;
        Ok(has_key)
    })
    .await?;
    let reason = if demo {
        Some("modo demo activo: desactívalo en Ajustes para usar la IA".to_string())
    } else if !has_key {
        Some("guarda la clave de OpenAI en Ajustes".to_string())
    } else {
        None
    };
    Ok(AssistantStatus {
        available: reason.is_none(),
        reason,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ports::EventSink;

    struct Null;
    impl EventSink for Null {
        fn emit(&self, _: &crate::domain::events::EventEnvelope) {}
    }

    /// Regresión: crear y soltar el cliente desde un comando async hacía caer la app.
    #[test]
    fn installing_the_client_from_blocking_tasks_does_not_panic() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let assistant = Arc::new(AssistantService::new(Arc::new(Null)));
        rt.block_on(async {
            let a = assistant.clone();
            tokio::task::spawn_blocking(move || {
                install_llm(&a, Some("sk-test-1".into())).unwrap();
                install_llm(&a, Some("sk-test-1".into())).unwrap();
                install_llm(&a, Some("sk-test-2".into())).unwrap();
                install_llm(&a, None).unwrap();
            })
            .await
            .unwrap();
        });
        assert!(!assistant.has_llm());
    }
}
