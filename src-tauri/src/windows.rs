//! Ventana flotante del teleprompter (segunda ventana de Tauri, SPEC §8).
//! No se oculta a la captura de pantalla ni evita indicadores del sistema (AGENTS.md).

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::domain::teleprompter::DisplayPrefs;
use crate::error::{AppError, AppResult};

pub const TELEPROMPTER: &str = "teleprompter";

fn err(e: tauri::Error) -> AppError {
    AppError::Internal(format!("ventana del teleprompter: {e}"))
}

/// Muestra la ventana (la crea si no existe) y la pone delante.
pub fn show_teleprompter(app: &AppHandle, prefs: &DisplayPrefs) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(TELEPROMPTER) {
        w.show().map_err(err)?;
        w.unminimize().map_err(err)?;
        w.set_always_on_top(prefs.always_on_top).map_err(err)?;
        w.set_focus().map_err(err)?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        TELEPROMPTER,
        WebviewUrl::App("index.html#teleprompter".into()),
    )
    .title("Teleprompter — Meeting Copilot")
    .inner_size(960.0, 380.0)
    .min_inner_size(420.0, 220.0)
    .always_on_top(prefs.always_on_top)
    // Fondo transparente para poder regular la opacidad desde la interfaz.
    .transparent(true)
    .build()
    .map_err(err)?;
    Ok(())
}

/// Atajo "mostrar teleprompter": si está visible lo oculta; si no, lo muestra.
pub fn toggle_teleprompter(app: &AppHandle, prefs: &DisplayPrefs) -> AppResult<()> {
    match app.get_webview_window(TELEPROMPTER) {
        Some(w) if w.is_visible().unwrap_or(false) => w.hide().map_err(err),
        _ => show_teleprompter(app, prefs),
    }
}

pub fn set_always_on_top(app: &AppHandle, on: bool) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(TELEPROMPTER) {
        w.set_always_on_top(on).map_err(err)?;
    }
    Ok(())
}

pub fn teleprompter_open(app: &AppHandle) -> bool {
    app.get_webview_window(TELEPROMPTER).is_some()
}

/// Ventana del asistente de preguntas (tercera ventana, SPEC §8).
pub const ASSISTANT: &str = "assistant";

fn assistant_err(e: tauri::Error) -> AppError {
    AppError::Internal(format!("ventana del asistente: {e}"))
}

pub fn show_assistant(app: &AppHandle) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(ASSISTANT) {
        w.show().map_err(assistant_err)?;
        w.unminimize().map_err(assistant_err)?;
        w.set_focus().map_err(assistant_err)?;
        return Ok(());
    }
    WebviewWindowBuilder::new(
        app,
        ASSISTANT,
        WebviewUrl::App("index.html#assistant".into()),
    )
    .title("Asistente — Meeting Copilot")
    .inner_size(520.0, 720.0)
    .min_inner_size(380.0, 420.0)
    .always_on_top(true)
    .build()
    .map_err(assistant_err)?;
    Ok(())
}

pub fn toggle_assistant(app: &AppHandle) -> AppResult<()> {
    match app.get_webview_window(ASSISTANT) {
        Some(w) if w.is_visible().unwrap_or(false) => w.hide().map_err(assistant_err),
        _ => show_assistant(app),
    }
}
