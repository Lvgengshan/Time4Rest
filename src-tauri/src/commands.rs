//! Tauri IPC commands. Names and payloads follow `AGENTS.md` §3.4 exactly;
//! `get_shortcut_status` is an additive read-only helper for the inline
//! conflict hint in the settings panel.

use tauri::{AppHandle, State};

use crate::{
    actions, autostart,
    config::AppConfig,
    hotkey::{self, ShortcutStatus},
    state::AppState,
    timer::TimerSnapshot,
    tray, window,
};

#[tauri::command]
pub fn get_state(app: AppHandle) -> TimerSnapshot {
    actions::current_snapshot(&app)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.lock().config.clone()
}

#[tauri::command]
pub fn update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: AppConfig,
) -> Result<AppConfig, String> {
    let config = patch.normalized();
    let previous = {
        let mut core = state.lock();
        let previous = core.config.clone();
        core.update_config(config.clone())
            .map_err(|error| error.to_string())?;
        previous
    };

    if previous.reset_shortcut != config.reset_shortcut
        || previous.toggle_hide_shortcut != config.toggle_hide_shortcut
    {
        let status = hotkey::install(&app, &config);
        state.lock().shortcut_status = status;
    }

    if previous.launch_at_login != config.launch_at_login {
        autostart::apply(&app, config.launch_at_login);
    }
    let snapshot = actions::current_snapshot(&app);
    let _ = window::reposition_if_needed(&app, &config, &snapshot);

    actions::emit_config(&app, &config);
    actions::emit_tick(&app, &snapshot);
    tray::sync(&app);

    Ok(config)
}

#[tauri::command]
pub fn reset_timer(app: AppHandle) -> TimerSnapshot {
    actions::reset_timer(&app)
}

#[tauri::command]
pub fn toggle_pause(app: AppHandle) -> TimerSnapshot {
    actions::toggle_pause(&app)
}

#[tauri::command]
pub fn toggle_visibility(app: AppHandle) -> TimerSnapshot {
    actions::toggle_visibility(&app)
}

#[tauri::command]
pub fn hide_settings_window(app: AppHandle) {
    window::hide_settings(&app);
}

#[tauri::command]
pub fn get_shortcut_status(state: State<'_, AppState>) -> ShortcutStatus {
    state.lock().shortcut_status.clone()
}
