//! Tauri IPC commands. Names and payloads follow `AGENTS.md` §3.4 exactly;
//! `get_shortcut_status` is an additive read-only helper for the inline
//! conflict hint in the settings panel.

use std::time::Instant;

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
pub fn get_state(state: State<'_, AppState>) -> TimerSnapshot {
    let core = state.lock();
    core.engine.snapshot_at(Instant::now())
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.lock().config.clone()
}

#[tauri::command]
pub fn update_config(app: AppHandle, state: State<'_, AppState>, patch: AppConfig) -> AppConfig {
    let config = patch.normalized();

    let snapshot = {
        let mut core = state.lock();
        core.config = config.clone();
        core.engine.set_cycle_minutes(config.cycle_minutes);
        core.engine
            .set_sleep_threshold_secs(config.sleep_reset_threshold_sec);
        let _ = core.storage.save_config(&config);
        core.engine.snapshot_at(Instant::now())
    };

    let status = hotkey::install(&app, &config);
    state.lock().shortcut_status = status;

    autostart::apply(&app, config.launch_at_login);
    let _ = window::apply_bar_config(&app, &config);

    actions::emit_config(&app, &config);
    actions::emit_tick(&app, &snapshot);
    tray::sync(&app);

    config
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
