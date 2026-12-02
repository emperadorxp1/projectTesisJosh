//! Comandos Tauri: frontera IPC. Validan la entrada y delegan en dominio/aplicación.
//! Nunca devuelven credenciales al frontend.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::application::demo_session::DemoSession;
use crate::domain::events::SCHEMA_VERSION;
use crate::domain::ports::Provider;
use crate::domain::settings::Settings;
use crate::error::{AppError, AppResult};
use crate::infrastructure::demo::sample_script;
use crate::infrastructure::secrets::validate_secret;
use crate::infrastructure::tauri_sink::TauriEventSink;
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
