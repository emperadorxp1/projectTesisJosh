//! Comandos Tauri: frontera IPC. Validan la entrada y delegan en dominio/aplicación.
//! Nunca devuelven credenciales al frontend.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::application::assistant::service::AssistantFeed;
use crate::application::demo_session::DemoSession;
use crate::application::hybrid::service::HybridFeed;
use crate::application::teleprompter_service::VoiceFeed;
use crate::application::transcription::pipeline::TranscriptionOptions;
use crate::application::transcription::sink_factory;
use crate::audio::turns::TurnConfig;
use crate::domain::audio::{AudioApp, AudioDevices, CaptureConfig};
use crate::domain::events::SCHEMA_VERSION;
use crate::domain::ports::{Provider, RealtimeTranscriber};
use crate::domain::settings::Settings;
use crate::error::{AppError, AppResult};
use crate::infrastructure::demo::sample_script;
use crate::infrastructure::secrets::validate_secret;
use crate::infrastructure::tauri_sink::TauriEventSink;
use crate::infrastructure::transcription::openai::OpenAiTranscriber;
use crate::state::AppState;

#[derive(Serialize)]
pub struct AppInfo {
    pub version: &'static str,
    pub event_schema_version: u32,
}

#[tauri::command]
pub fn get_app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        event_schema_version: SCHEMA_VERSION,
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    state.settings.load().await
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> AppResult<Settings> {
    state.settings.save(&settings).await?;
    tracing::info!("ajustes actualizados");
    state.settings.load().await
}

fn provider(id: &str) -> AppResult<Provider> {
    Provider::parse(id).ok_or_else(|| AppError::Validation(format!("proveedor desconocido: {id}")))
}

#[tauri::command]
pub fn set_provider_secret(
    state: State<'_, AppState>,
    provider_id: String,
    secret: String,
) -> AppResult<()> {
    let p = provider(&provider_id)?;
    let secret = secret.trim();
    validate_secret(p, secret)?;
    state.secrets.set(p, secret)?;
    tracing::info!(provider = p.id(), "credencial guardada");
    Ok(())
}

#[tauri::command]
pub fn has_provider_secret(state: State<'_, AppState>, provider_id: String) -> AppResult<bool> {
    Ok(state.secrets.get(provider(&provider_id)?)?.is_some())
}

#[tauri::command]
pub fn delete_provider_secret(state: State<'_, AppState>, provider_id: String) -> AppResult<bool> {
    let p = provider(&provider_id)?;
    let deleted = state.secrets.delete(p)?;
    tracing::info!(provider = p.id(), deleted, "credencial borrada");
    Ok(deleted)
}

/// Inicia una sesión de demostración (sin audio ni red). Devuelve su `session_id`.
#[tauri::command]
pub async fn start_demo(app: AppHandle, state: State<'_, AppState>) -> AppResult<String> {
    if state.capture.is_running() {
        return Err(AppError::Conflict(
            "detén la captura de audio antes de iniciar la demo".into(),
        ));
    }
    let mut slot = state
        .demo
        .lock()
        .map_err(|_| AppError::Internal("estado bloqueado".into()))?;
    if slot.as_ref().is_some_and(|s| !s.is_finished()) {
        return Err(AppError::Conflict(
            "ya hay una sesión de demo en curso".into(),
        ));
    }
    let sink = Arc::new(TauriEventSink::new(app));
    // Comando async: corre dentro del runtime tokio de Tauri, así que `tokio::spawn` es válido.
    let session = DemoSession::start(sink, sample_script(), Duration::from_millis(100));
    let id = session.session_id.clone();
    *slot = Some(session);
    tracing::info!("sesión de demo iniciada");
    Ok(id)
}

#[tauri::command]
pub fn stop_demo(state: State<'_, AppState>) -> AppResult<()> {
    let mut slot = state
        .demo
        .lock()
        .map_err(|_| AppError::Internal("estado bloqueado".into()))?;
    if let Some(session) = slot.take() {
        session.stop();
        tracing::info!("sesión de demo detenida");
    }
    Ok(())
}

pub(crate) fn demo_running(state: &AppState) -> bool {
    state
        .demo
        .lock()
        .map(|d| d.as_ref().is_some_and(|s| !s.is_finished()))
        .unwrap_or(false)
}

/// Las operaciones de audio bloquean (COM, apertura de dispositivos): fuera del hilo principal.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Internal(format!("tarea de audio fallida: {e}")))?
}

#[tauri::command]
pub async fn list_audio_devices(state: State<'_, AppState>) -> AppResult<AudioDevices> {
    let c = state.capture.clone();
    blocking(move || c.list_devices()).await
}

#[tauri::command]
pub async fn list_audio_apps(state: State<'_, AppState>) -> AppResult<Vec<AudioApp>> {
    let c = state.capture.clone();
    blocking(move || c.list_apps()).await
}

/// Inicia la captura real. Exige consentimiento explícito en `config`. Devuelve el `session_id`.
#[tauri::command]
pub async fn start_session(
    app: AppHandle,
    state: State<'_, AppState>,
    config: CaptureConfig,
) -> AppResult<String> {
    start_capture(app, &state, config, None).await
}

/// Arranque común de la captura (pestaña Captura y modo voz del teleprompter). `turns` permite
/// otros turnos (el modo voz usa turnos cortos, D-025).
pub(crate) async fn start_capture(
    app: AppHandle,
    state: &AppState,
    config: CaptureConfig,
    turns: Option<TurnConfig>,
) -> AppResult<String> {
    if demo_running(state) {
        return Err(AppError::Conflict(
            "detén la demo antes de capturar audio real".into(),
        ));
    }
    let settings = state.settings.load().await?;
    // La clave se lee aquí, en el backend, y solo la usa el adaptador (nunca llega a la UI).
    let connector: Option<Arc<dyn RealtimeTranscriber>> = if settings.demo_mode {
        None
    } else {
        let secrets = state.secrets.clone();
        blocking(move || secrets.get(Provider::OpenAi))
            .await?
            .map(|key| Arc::new(OpenAiTranscriber::new(key)) as Arc<dyn RealtimeTranscriber>)
    };
    let factory = sink_factory(
        config.transcribe,
        settings.demo_mode,
        connector,
        TranscriptionOptions {
            languages: settings.transcription_languages.clone(),
            turns: turns.unwrap_or_default(),
            ..Default::default()
        },
    );
    let c = state.capture.clone();
    // Las transcripciones llegan también al teleprompter (modo voz) y al asistente; el estado
    // de la captura, a la sesión híbrida.
    crate::assistant_commands::refresh_llm(state).await?;
    let sink = Arc::new(AssistantFeed::new(
        Arc::new(HybridFeed::new(
            Arc::new(VoiceFeed::new(
                Arc::new(TauriEventSink::new(app)),
                state.teleprompter.clone(),
            )),
            state.hybrid.clone(),
        )),
        state.assistant.clone(),
    ));
    let id = blocking(move || c.start(sink, &config, factory)).await?;
    tracing::info!("captura iniciada");
    Ok(id)
}

#[tauri::command]
pub async fn stop_session(state: State<'_, AppState>, session_id: String) -> AppResult<()> {
    let c = state.capture.clone();
    blocking(move || c.stop(&session_id)).await
}

#[tauri::command]
pub fn set_capture_paused(
    state: State<'_, AppState>,
    session_id: String,
    paused: bool,
) -> AppResult<()> {
    state.capture.set_paused(&session_id, paused)
}
