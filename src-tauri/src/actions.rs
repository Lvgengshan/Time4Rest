//! State transitions shared by IPC commands, tray items and global shortcuts.
//!
//! Every mutation happens under the single application mutex, then UI events,
//! tray copy and native window visibility are updated outside the lock. This
//! keeps the state machine consistent even when a shortcut, a tray click and a
//! settings change arrive at the same time.

use std::time::{Instant, SystemTime};

use chrono::{Local, NaiveDate};
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    hotkey::ShortcutAction,
    state::{AppState, CoreState},
    storage::DailyStats,
    timer::TimerSnapshot,
    tray, window,
};

pub fn current_snapshot(app: &AppHandle) -> TimerSnapshot {
    let state = app.state::<AppState>();
    let core = state.lock();
    core.engine.snapshot_at(Instant::now())
}

pub fn tick_once(app: &AppHandle) {
    let today = Local::now().date_naive();
    let (snapshot, config) = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        let report = core.engine.tick(Instant::now(), SystemTime::now(), today);
        if report.stats_changed {
            persist_stats(&core, today);
        }
        (report.snapshot, core.config.clone())
    };

    emit_tick(app, &snapshot);
    tray::sync(app);
    window::reposition_if_needed(app, &config);
}

pub fn reset_timer(app: &AppHandle) -> TimerSnapshot {
    let today = Local::now().date_naive();
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        let report = core.engine.reset(Instant::now(), SystemTime::now(), today);
        if report.stats_changed {
            persist_stats(&core, today);
        }
        report.snapshot
    };

    after_change(app, &snapshot);
    snapshot
}

pub fn toggle_pause(app: &AppHandle) -> TimerSnapshot {
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        core.engine.toggle_pause(Instant::now());
        core.engine.snapshot_at(Instant::now())
    };

    after_change(app, &snapshot);
    snapshot
}

pub fn toggle_visibility(app: &AppHandle) -> TimerSnapshot {
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        core.engine.toggle_visibility();
        core.engine.snapshot_at(Instant::now())
    };

    window::set_bar_visible(app, snapshot.is_visible);
    after_change(app, &snapshot);
    snapshot
}

/// "投屏免打扰": pause the current round and hide the bar in one atomic step.
pub fn pause_and_hide(app: &AppHandle) -> TimerSnapshot {
    let snapshot = {
        let state = app.state::<AppState>();
        let mut core = state.lock();
        if !core.engine.is_paused() {
            core.engine.toggle_pause(Instant::now());
        }
        core.engine.set_visible(false);
        core.engine.snapshot_at(Instant::now())
    };

    window::set_bar_visible(app, false);
    after_change(app, &snapshot);
    snapshot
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
    emit_tick(app, snapshot);
    tray::sync(app);
}

fn persist_stats(core: &CoreState, today: NaiveDate) {
    let stats = DailyStats::new(today, core.engine.rest_count());
    let _ = core.storage.save_stats(&stats);
}
