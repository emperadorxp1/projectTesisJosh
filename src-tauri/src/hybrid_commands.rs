//! Comandos IPC del modo híbrido (SPEC §5.6, §6): exposición con teleprompter por voz y
//! asistencia de preguntas remotas. La captura exige consentimiento explícito.

use tauri::{AppHandle, State};

use crate::commands::{blocking, start_capture};
use crate::domain::audio::{CaptureConfig, TranscribeTargets};
use crate::domain::hybrid::{HybridAction, HybridConfig, HybridPrefs, HybridState};
use crate::domain::ports::Provider;
use crate::domain::teleprompter::{TeleprompterAction, TeleprompterMode};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::teleprompter_commands::{control, open_script, voice_turns};

pub const KEY_HYBRID: &str = "hybrid.prefs";

fn take_session(state: &AppState) -> Option<String> {
    state.hybrid_session.lock().ok().and_then(|mut s| s.take())
}

/// Abre el guion, captura micrófono y audio remoto (ambos transcritos), pone el teleprompter en
/// modo voz y empieza a atender preguntas remotas.
#[tauri::command]
pub async fn start_hybrid(
    app: AppHandle,
    state: State<'_, AppState>,
    config: HybridConfig,
) -> AppResult<HybridState> {
    if !config.consent {
        return Err(AppError::Validation(
            "hace falta tu consentimiento para capturar el micrófono y el audio remoto".into(),
        ));
    }
    if state.hybrid.is_active() {
        return Err(AppError::Conflict(
            "ya hay una exposición con preguntas en curso".into(),
        ));
    }
    if state.capture.is_running() {
        return Err(AppError::Conflict(
            "detén la captura en curso antes de empezar la exposición".into(),
        ));
    }
    let settings = state.settings.load().await?;
    if settings.demo_mode {
        return Err(AppError::Validation(
            "el modo híbrido usa OpenAI: desactiva el modo demo en Ajustes".into(),
        ));
    }
    let secrets = state.secrets.clone();
    if blocking(move || secrets.get(Provider::OpenAi))
        .await?
        .is_none()
    {
        return Err(AppError::Validation(
            "falta la clave de OpenAI: guárdala en Ajustes".into(),
        ));
    }
    open_script(&app, &state, &config.script_id).await?;
    let capture = CaptureConfig {
        mic: Some(config.mic),
        remote: Some(config.remote),
        consent: true,
        transcribe: TranscribeTargets {
            mic: true,
            remote: true,
        },
    };
    // Turnos cortos (D-025): el micrófono mueve el cursor a menudo; las preguntas remotas se
    // reconstruyen uniendo fragmentos cercanos (D-028).
    let id = start_capture(app.clone(), &state, capture, Some(voice_turns())).await?;
    if let Ok(mut s) = state.hybrid_session.lock() {
        *s = Some(id);
    }
    control(
        &state,
        &TeleprompterAction::SetMode {
            mode: TeleprompterMode::Voice,
        },
    )
    .await?;
    control(&state, &TeleprompterAction::Start).await?;
    state.hybrid.start();
    tracing::info!("modo híbrido iniciado");
    Ok(state.hybrid.state())
}

/// Termina la sesión híbrida: detiene su captura y pausa el guion (guardando la posición).
pub async fn end_hybrid(state: &AppState) {
    if let Some(id) = take_session(state) {
        let c = state.capture.clone();
        if let Err(e) = blocking(move || c.stop(&id)).await {
            tracing::info!("la captura del modo híbrido ya estaba detenida: {e}");
        }
    }
    if state.hybrid.is_active() {
        state.hybrid.finish();
        if state.teleprompter.state().is_some_and(|s| s.playing) {
            let _ = control(state, &TeleprompterAction::Pause).await;
        }
        tracing::info!("modo híbrido terminado");
    }
}

#[tauri::command]
pub async fn stop_hybrid(state: State<'_, AppState>) -> AppResult<HybridState> {
    end_hybrid(&state).await;
    Ok(state.hybrid.state())
}

#[tauri::command]
pub fn hybrid_control(state: State<'_, AppState>, action: HybridAction) -> AppResult<HybridState> {
    if !state.hybrid.is_active() {
        return Err(AppError::Validation(
            "no hay ninguna exposición con preguntas en curso".into(),
        ));
    }
    Ok(state.hybrid.control(&action))
}

#[tauri::command]
pub fn get_hybrid_state(state: State<'_, AppState>) -> HybridState {
    state.hybrid.state()
}

#[tauri::command]
pub async fn get_hybrid_prefs(state: State<'_, AppState>) -> AppResult<HybridPrefs> {
    let raw = state.settings.get_raw(KEY_HYBRID).await?;
    Ok(raw
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default())
}

#[tauri::command]
pub async fn save_hybrid_prefs(
    state: State<'_, AppState>,
    prefs: HybridPrefs,
) -> AppResult<HybridPrefs> {
    let json = serde_json::to_string(&prefs)
        .map_err(|e| AppError::Internal(format!("preferencias: {e}")))?;
    state.settings.set_raw(KEY_HYBRID, &json).await?;
    state.hybrid.set_auto_pause(prefs.auto_pause);
    Ok(prefs)
}
