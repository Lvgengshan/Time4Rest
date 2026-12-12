//! State transitions shared by IPC commands, tray items and global shortcuts.
//!
//! Mutations and native side effects run in order on the event loop. No core
//! lock is held while calling into the window or tray APIs.

use std::time::Instant;

use chrono::Local;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    clock,
    hotkey::{self, ShortcutAction, ShortcutStatus},
    state::{AppState, CoreState},
    timer::TimerSnapshot,
    tray, window,
};

pub fn current_snapshot(app: &AppHandle) -> TimerSnapshot {
    let state = app.state::<AppState>();
    let mut core = state.lock();
    advance(&mut core, Instant::now())
}

pub fn tick_once(app: &AppHandle) {
    let (snapshot, config) = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        (advance(&mut core, Instant::now()), core.config.clone())
    };

    // Resize before broadcasting so the overtime canvas is already at its
    // final height when the renderer receives the first overtime snapshot.
    let _ = window::reposition_if_needed(app, &config, &snapshot);
    emit_tick(app, &snapshot);
    tray::sync(app);
}

pub fn reset_timer(app: &AppHandle) -> TimerSnapshot {
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        core.reset_timer(
            Instant::now(),
            clock::suspended_time(),
            Local::now().date_naive(),
        )
    };

    after_change(app, &snapshot);
    snapshot
}

pub fn toggle_pause(app: &AppHandle) -> TimerSnapshot {
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        let now = Instant::now();
        advance(&mut core, now);
        core.engine.toggle_pause(now);
        core.engine.snapshot_at(now)
    };

    after_change(app, &snapshot);
    snapshot
}

pub fn toggle_visibility(app: &AppHandle) -> TimerSnapshot {
    let state = app.state::<AppState>();
    let (target_visible, config, predicted) = {
        let mut core = state.lock();
        let current = advance(&mut core, Instant::now());
        let target_visible = !current.is_visible;
        let predicted = TimerSnapshot {
            is_visible: target_visible,
            ..current
        };
        (target_visible, core.config.clone(), predicted)
    };

    // Resize before showing and after hiding so the outgoing frame never
    // appears visibly collapsed with a stale canvas.
    let ready = !target_visible || window::reposition_if_needed(app, &config, &predicted).is_ok();
    let changed = ready && window::set_bar_visible(app, target_visible).is_ok();
    let snapshot = {
        let mut core = state.lock();
        if changed {
            core.engine.set_visible(target_visible);
        }
        core.engine.snapshot_at(Instant::now())
    };

    after_change(app, &snapshot);
    snapshot
}

/// "投屏免打扰": pause the current round and hide the bar in one atomic step.
pub fn pause_and_hide(app: &AppHandle) -> TimerSnapshot {
    let hidden = window::set_bar_visible(app, false).is_ok();
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        let now = Instant::now();
        advance(&mut core, now);
        if !core.engine.is_paused() {
            core.engine.toggle_pause(now);
        }
        if hidden {
            core.engine.set_visible(false);
        }
        core.engine.snapshot_at(now)
    };

    after_change(app, &snapshot);
    snapshot
}

/// Suspend both global shortcuts for the duration of key recording.
pub fn begin_global_shortcut_recording(app: &AppHandle) -> ShortcutStatus {
    let status = hotkey::suspend(app);
    app.state::<AppState>()
        .lock()
        .begin_shortcut_recording(status.clone());
    status
}

/// Force every global shortcut back to the current config. Used when recording
/// ends, when the settings panel closes/hides, and on every config update so a
/// failed or interrupted recording can never leave shortcuts unregistered.
pub fn restore_global_shortcuts(app: &AppHandle) -> ShortcutStatus {
    let config = app.state::<AppState>().lock().config.clone();
    let status = hotkey::install(app, &config);
    app.state::<AppState>()
        .lock()
        .finish_shortcut_recording(status.clone());
    status
}

pub fn handle_shortcut(app: &AppHandle, action: ShortcutAction) {
    match action {
        ShortcutAction::Reset => {
            reset_timer(app);
        }
        ShortcutAction::ToggleVisibility => {
            toggle_visibility(app);
        }
    }
}

pub fn emit_tick(app: &AppHandle, snapshot: &TimerSnapshot) {
    let _ = app.emit("timer:tick", snapshot);
}

pub fn emit_config(app: &AppHandle, config: &crate::config::AppConfig) {
    let _ = app.emit("config:changed", config);
}

fn after_change(app: &AppHandle, snapshot: &TimerSnapshot) {
    let config = app.state::<AppState>().lock().config.clone();
    let _ = window::reposition_if_needed(app, &config, snapshot);
    emit_tick(app, snapshot);
    tray::sync(app);
}

fn advance(core: &mut CoreState, now: Instant) -> TimerSnapshot {
    core.advance(now, clock::suspended_time(), Local::now().date_naive())
}
