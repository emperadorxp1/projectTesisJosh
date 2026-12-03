//! Comandos del teleprompter y de los guiones (frontera IPC).

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::application::teleprompter_service::SavedPosition;
use crate::domain::script::{Script, ScriptDraft, ScriptSummary, words};
use crate::domain::teleprompter::{
    DisplayPrefs, ShortcutAction, ShortcutConfig, TeleprompterAction, TeleprompterState,
};
use crate::error::{AppError, AppResult};
use crate::infrastructure::persistence::SettingsStore;
use crate::shortcuts::ShortcutStatus;
use crate::state::AppState;
use crate::windows;

pub const KEY_DISPLAY: &str = "teleprompter.display";
pub const KEY_SHORTCUTS: &str = "shortcuts";

#[derive(Serialize)]
pub struct SectionView {
    pub title: String,
    pub words: Vec<String>,
}

/// Lo que pinta la ventana del teleprompter: palabras por sección (tokenizadas en Rust) y estado.
#[derive(Serialize)]
pub struct TeleprompterView {
    pub script_id: String,
    pub title: String,
    pub revision: i64,
    pub sections: Vec<SectionView>,
    pub state: TeleprompterState,
}

fn view(script: &Script, state: TeleprompterState) -> TeleprompterView {
    TeleprompterView {
        script_id: script.id.clone(),
        title: script.title.clone(),
        revision: script.revision,
        sections: script
            .sections
            .iter()
            .map(|s| SectionView {
                title: s.title.clone(),
                words: words(&s.content),
            })
            .collect(),
        state,
    }
}

fn lock<T>(m: &std::sync::Mutex<T>) -> AppResult<std::sync::MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| AppError::Internal("estado bloqueado".into()))
}

pub async fn persist_position(settings: &SettingsStore, save: SavedPosition) {
    let key = SavedPosition::key(&save.script_id);
    match serde_json::to_string(&save) {
        Ok(json) => {
            if let Err(e) = settings.set_raw(&key, &json).await {
                tracing::warn!("no se pudo guardar la posición del guion: {e}");
            }
        }
        Err(e) => tracing::warn!("posición no serializable: {e}"),
    }
}

async fn saved_position(settings: &SettingsStore, script_id: &str) -> Option<SavedPosition> {
    let raw = settings
        .get_raw(&SavedPosition::key(script_id))
        .await
        .ok()??;
    serde_json::from_str(&raw).ok()
}

/// Aplica una acción y guarda la posición si la lectura quedó parada.
pub async fn control(
    state: &AppState,
    action: &TeleprompterAction,
) -> AppResult<TeleprompterState> {
    let (st, save) = state.teleprompter.control(action)?;
    if let Some(save) = save {
        persist_position(&state.settings, save).await;
    }
    Ok(st)
}

/// Ejecuta la acción de un atajo global.
pub fn dispatch_shortcut(app: &AppHandle, action: ShortcutAction) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let result = match action {
            ShortcutAction::Show => {
                let prefs = lock(&state.display).map(|p| p.clone());
                // Puede crear la ventana de nuevo: hay que registrar los atajos de control.
                let r = prefs.and_then(|p| windows::toggle_teleprompter(&app, &p));
                refresh_shortcuts(&app);
                r
            }
            ShortcutAction::Toggle => control(&state, &TeleprompterAction::Toggle).await.map(drop),
            ShortcutAction::NextSection => control(&state, &TeleprompterAction::NextSection)
                .await
                .map(drop),
            ShortcutAction::PrevSection => control(&state, &TeleprompterAction::PrevSection)
                .await
                .map(drop),
            ShortcutAction::Resume => control(&state, &TeleprompterAction::Resume).await.map(drop),
        };
        if let Err(e) = result {
            tracing::info!(?action, "atajo sin efecto: {e}");
        }
    });
}

/// Registra los atajos según el estado actual de la ventana del teleprompter.
pub fn refresh_shortcuts(app: &AppHandle) -> Vec<ShortcutStatus> {
    refresh_shortcuts_with(app, windows::teleprompter_open(app))
}

/// Igual que `refresh_shortcuts`, con el estado de la ventana indicado explícitamente
/// (al destruirse, la ventana aún figura como abierta).
pub fn refresh_shortcuts_with(app: &AppHandle, teleprompter_open: bool) -> Vec<ShortcutStatus> {
    let state = app.state::<AppState>();
    let config = lock(&state.shortcut_config)
        .map(|c| c.clone())
        .unwrap_or_default();
    state.shortcuts.apply(app, &config, teleprompter_open)
}

#[tauri::command]
pub async fn list_scripts(state: State<'_, AppState>) -> AppResult<Vec<ScriptSummary>> {
    state.scripts.list().await
}

#[tauri::command]
pub async fn get_script(state: State<'_, AppState>, id: String) -> AppResult<Script> {
    state.scripts.get(&id).await
}

#[tauri::command]
pub async fn save_script(state: State<'_, AppState>, draft: ScriptDraft) -> AppResult<Script> {
    let script = state.scripts.save(&draft).await?;
    // Si es el guion abierto, se recarga conservando la posición (limitada al nuevo texto).
    if let Some(open) = state.teleprompter.state()
        && open.script_id == script.id
    {
        let keep = SavedPosition {
            script_id: script.id.clone(),
            revision: script.revision,
            position: open.position.floor(),
        };
        let (st, _) = state.teleprompter.load(&script, Some(keep));
        persist_position(
            &state.settings,
            SavedPosition {
                script_id: script.id.clone(),
                revision: st.revision,
                position: st.position,
            },
        )
        .await;
    }
    tracing::info!(revision = script.revision, "guion guardado");
    Ok(script)
}

#[tauri::command]
pub async fn delete_script(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.teleprompter.close(Some(&id));
    state.settings.delete_raw(&SavedPosition::key(&id)).await?;
    state.scripts.delete(&id).await
}

/// Abre un guion en el teleprompter y muestra la ventana flotante.
#[tauri::command]
pub async fn open_teleprompter(
    app: AppHandle,
    state: State<'_, AppState>,
    script_id: String,
) -> AppResult<TeleprompterView> {
    let script = state.scripts.get(&script_id).await?;
    let saved = saved_position(&state.settings, &script_id).await;
    let (st, previous) = state.teleprompter.load(&script, saved);
    if let Some(prev) = previous {
        persist_position(&state.settings, prev).await;
    }
    let prefs = lock(&state.display)?.clone();
    windows::show_teleprompter(&app, &prefs)?;
    refresh_shortcuts(&app);
    Ok(view(&script, st))
}

/// Guion abierto (para la ventana del teleprompter al montarse).
#[tauri::command]
pub async fn get_teleprompter_view(
    state: State<'_, AppState>,
) -> AppResult<Option<TeleprompterView>> {
    let Some(st) = state.teleprompter.state() else {
        return Ok(None);
    };
    let script = state.scripts.get(&st.script_id).await?;
    Ok(Some(view(&script, st)))
}

#[tauri::command]
pub async fn teleprompter_control(
    state: State<'_, AppState>,
    action: TeleprompterAction,
) -> AppResult<TeleprompterState> {
    control(&state, &action).await
}

#[tauri::command]
pub fn get_teleprompter_display(state: State<'_, AppState>) -> AppResult<DisplayPrefs> {
    Ok(lock(&state.display)?.clone())
}

#[tauri::command]
pub async fn save_teleprompter_display(
    app: AppHandle,
    state: State<'_, AppState>,
    prefs: DisplayPrefs,
) -> AppResult<DisplayPrefs> {
    prefs.validate()?;
    let json = serde_json::to_string(&prefs)
        .map_err(|e| AppError::Internal(format!("preferencias: {e}")))?;
    state.settings.set_raw(KEY_DISPLAY, &json).await?;
    windows::set_always_on_top(&app, prefs.always_on_top)?;
    *lock(&state.display)? = prefs.clone();
    Ok(prefs)
}

#[derive(Serialize)]
pub struct ShortcutsView {
    pub config: ShortcutConfig,
    pub status: Vec<ShortcutStatus>,
}

#[tauri::command]
pub fn get_shortcuts(state: State<'_, AppState>) -> AppResult<ShortcutsView> {
    Ok(ShortcutsView {
        config: lock(&state.shortcut_config)?.clone(),
        status: state.shortcuts.status(),
    })
}

#[tauri::command]
pub async fn save_shortcuts(
    app: AppHandle,
    state: State<'_, AppState>,
    config: ShortcutConfig,
) -> AppResult<ShortcutsView> {
    config.validate()?;
    for b in &config.bindings {
        if !b.accelerator.trim().is_empty() && crate::shortcuts::parse(&b.accelerator).is_none() {
            return Err(AppError::Validation(format!(
                "combinación no válida: {}",
                b.accelerator
            )));
        }
    }
    let json =
        serde_json::to_string(&config).map_err(|e| AppError::Internal(format!("atajos: {e}")))?;
    state.settings.set_raw(KEY_SHORTCUTS, &json).await?;
    *lock(&state.shortcut_config)? = config.clone();
    let status = refresh_shortcuts(&app);
    Ok(ShortcutsView { config, status })
}
