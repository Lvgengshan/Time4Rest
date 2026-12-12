//! Tauri IPC commands. Names and payloads follow `AGENTS.md` §3.4 exactly;
//! `get_shortcut_status` is an additive read-only helper for the inline
//! conflict hint in the settings panel.

use tauri::{AppHandle, State};

use crate::{
    actions, autostart, config::AppConfig, hotkey::ShortcutStatus, state::AppState,
    timer::TimerSnapshot, tray, window,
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
    let (previous, update_result) = {
        let mut core = state.lock();
        let previous = core.config.clone();
        let update_result = core.update_config(config.clone());
        (previous, update_result)
    };

    // A recording session may have suspended shortcuts before this save, and
    // a damaged config may have left them unregistered. Reinstall every time as
    // the authoritative recovery path, including when persistence itself fails.
    actions::restore_global_shortcuts(&app);
    update_result.map_err(|error| error.to_string())?;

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
pub fn set_shortcut_recording(app: AppHandle, recording: bool) -> ShortcutStatus {
    if recording {
        actions::begin_global_shortcut_recording(&app)
    } else {
        actions::restore_global_shortcuts(&app)
    }
}

#[tauri::command]
pub fn hide_settings_window(app: AppHandle) {
    actions::restore_global_shortcuts(&app);
    window::hide_settings(&app);
}

#[tauri::command]
pub fn get_shortcut_status(state: State<'_, AppState>) -> ShortcutStatus {
    state.lock().shortcut_status.clone()
}
