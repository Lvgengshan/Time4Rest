//! System tray icon and menu.
//!
//! The menu mirrors the state machine: the status line is read-only, and the
//! pause/visibility labels always describe the next action. All copy is local
//! and is refreshed at most once per change to avoid needless main-thread work.

use std::sync::Mutex;
use std::time::Instant;

use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, Wry,
};

use crate::{
    actions, config::AppConfig, hotkey::display_shortcut, state::AppState, timer::TimerSnapshot,
};

const MENU_STATUS: &str = "tray.status";
const MENU_RESET: &str = "tray.reset";
const MENU_PAUSE: &str = "tray.pause";
const MENU_VISIBILITY: &str = "tray.visibility";
const MENU_DND: &str = "tray.dnd";
const MENU_SETTINGS: &str = "tray.settings";
const MENU_QUIT: &str = "tray.quit";

pub struct TrayHandles {
    status: MenuItem<Wry>,
    reset: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    visibility: MenuItem<Wry>,
    cache: Mutex<TrayCache>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayCache {
    status: String,
    reset: String,
    paused: bool,
    visible: bool,
}

pub fn setup(app: &AppHandle, snapshot: &TimerSnapshot, config: &AppConfig) -> tauri::Result<()> {
    let status_text = status_text(snapshot, config);
    let reset_text = reset_label(config);

    let status = MenuItem::with_id(app, MENU_STATUS, &status_text, false, None::<&str>)?;
    let reset = MenuItem::with_id(app, MENU_RESET, &reset_text, true, None::<&str>)?;
    let pause = MenuItem::with_id(
        app,
        MENU_PAUSE,
        pause_label(snapshot.is_paused),
        true,
        None::<&str>,
    )?;
    let visibility = MenuItem::with_id(
        app,
        MENU_VISIBILITY,
        visibility_label(snapshot.is_visible),
        true,
        None::<&str>,
    )?;
    let dnd = MenuItem::with_id(
        app,
        MENU_DND,
        "投屏免打扰（暂停并隐藏）",
        true,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, MENU_SETTINGS, "偏好设置…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "退出 Time4Rest", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &status,
            &reset,
            &pause,
            &visibility,
            &dnd,
            &separator,
            &settings,
            &quit,
        ],
    )?;

    let icon = Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    TrayIconBuilder::with_id("time4rest")
        .icon_templated(icon)
        .tooltip("Time4Rest")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .build(app)?;

    let _ = app.manage(TrayHandles {
        status,
        reset,
        pause,
        visibility,
        cache: Mutex::new(TrayCache {
            status: status_text,
            reset: reset_text,
            paused: snapshot.is_paused,
            visible: snapshot.is_visible,
        }),
    });

    Ok(())
}

/// Refreshes the menu copy from current engine state. Called once per tick and
/// after every user action.
pub fn sync(app: &AppHandle) {
    let Some(handles) = app.try_state::<TrayHandles>() else {
        return;
    };

    let (snapshot, config) = {
        let state = app.state::<AppState>();
        let core = state.lock();
        (core.engine.snapshot_at(Instant::now()), core.config.clone())
    };

    let status_text = status_text(&snapshot, &config);
    let reset_text = reset_label(&config);
    let mut cache = handles
        .cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());

    if cache.status != status_text && handles.status.set_text(&status_text).is_ok() {
        cache.status = status_text;
    }
    if cache.reset != reset_text && handles.reset.set_text(&reset_text).is_ok() {
        cache.reset = reset_text;
    }
    if cache.paused != snapshot.is_paused
        && handles
            .pause
            .set_text(pause_label(snapshot.is_paused))
            .is_ok()
    {
        cache.paused = snapshot.is_paused;
    }
    if cache.visible != snapshot.is_visible
        && handles
            .visibility
            .set_text(visibility_label(snapshot.is_visible))
            .is_ok()
    {
        cache.visible = snapshot.is_visible;
    }
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        MENU_RESET => {
            actions::reset_timer(app);
        }
        MENU_PAUSE => {
            actions::toggle_pause(app);
        }
        MENU_VISIBILITY => {
            actions::toggle_visibility(app);
        }
        MENU_DND => {
            actions::pause_and_hide(app);
        }
        MENU_SETTINGS => {
            crate::window::show_settings(app);
        }
        MENU_QUIT => {
            app.exit(0);
        }
        _ => {}
    }
}

pub fn status_text(snapshot: &TimerSnapshot, config: &AppConfig) -> String {
    let worked_minutes = snapshot.elapsed_sec / 60;
    format!(
        "已工作 {worked_minutes}m / {}m · 今日休息 {} 次",
        config.cycle_minutes, snapshot.today_rest_count
    )
}

fn reset_label(config: &AppConfig) -> String {
    format!(
        "立即休息并重置    {}",
        display_shortcut(&config.reset_shortcut)
    )
}

fn pause_label(paused: bool) -> &'static str {
    if paused {
        "继续计时"
    } else {
        "暂停计时"
    }
}

fn visibility_label(visible: bool) -> &'static str {
    if visible {
        "隐藏色带"
    } else {
        "显示色带"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::Phase;

    fn snapshot() -> TimerSnapshot {
        TimerSnapshot {
            elapsed_sec: 24 * 60,
            target_sec: 45 * 60,
            overtime_sec: 0,
            progress: 24.0 / 45.0,
            phase: Phase::Green,
            is_overtime: false,
            is_paused: false,
            is_visible: true,
            today_rest_count: 3,
        }
    }

    #[test]
    fn status_line_matches_the_product_contract() {
        let text = status_text(&snapshot(), &AppConfig::default());
        assert_eq!(text, "已工作 24m / 45m · 今日休息 3 次");
    }

    #[test]
    fn action_labels_describe_the_next_action() {
        assert_eq!(pause_label(false), "暂停计时");
        assert_eq!(pause_label(true), "继续计时");
        assert_eq!(visibility_label(true), "隐藏色带");
        assert_eq!(visibility_label(false), "显示色带");
    }

    #[test]
    fn reset_label_includes_the_configured_shortcut() {
        let text = reset_label(&AppConfig::default());
        assert!(text.starts_with("立即休息并重置"));
        assert!(text.ends_with('R'), "label: {text}");
    }
}
