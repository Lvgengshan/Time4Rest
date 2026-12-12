//! Global shortcut registration with silent degradation.
//!
//! Registration failures (another app owns the combination, the accelerator is
//! malformed, ...) are stored in [`ShortcutStatus`] so the settings panel can
//! show a non-intrusive inline hint. Nothing is ever surfaced as a dialog.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::{actions, config::AppConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    Reset,
    ToggleVisibility,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutStatus {
    pub reset_registered: bool,
    pub toggle_registered: bool,
    pub reset_error: Option<String>,
    pub toggle_error: Option<String>,
}

/// Temporarily unregisters every global shortcut while the settings panel is
/// recording a new combination. The returned status deliberately reports both
/// shortcuts as unregistered and error-free on success; callers restore them by
/// running [`install`] with the current config.
pub fn suspend(app: &AppHandle) -> ShortcutStatus {
    match app.global_shortcut().unregister_all() {
        Ok(()) => ShortcutStatus::default(),
        Err(error) => {
            let message = error.to_string();
            ShortcutStatus {
                reset_registered: false,
                toggle_registered: false,
                reset_error: Some(message.clone()),
                toggle_error: Some(message),
            }
        }
    }
}

/// Replaces every registered shortcut with the accelerators in `config`.
/// Always succeeds from the caller's point of view: failures are reported in
/// the returned status instead of being propagated.
pub fn install(app: &AppHandle, config: &AppConfig) -> ShortcutStatus {
    let manager = app.global_shortcut();
    if let Err(error) = manager.unregister_all() {
        return ShortcutStatus {
            reset_error: Some(error.to_string()),
            toggle_error: Some(error.to_string()),
            ..ShortcutStatus::default()
        };
    }

    let register = |shortcut: Shortcut, action| {
        manager
            .on_shortcut(shortcut, move |app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    let handle = app.clone();
                    let _ =
                        app.run_on_main_thread(move || actions::handle_shortcut(&handle, action));
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(shortcut)
    };
    let reset = parse_shortcut(&config.reset_shortcut)
        .and_then(|shortcut| register(shortcut, ShortcutAction::Reset));
    let toggle = parse_shortcut(&config.toggle_hide_shortcut).and_then(|shortcut| {
        if reset
            .as_ref()
            .is_ok_and(|reset| reset.id() == shortcut.id())
        {
            return Err("Shortcut already assigned".into());
        }
        register(shortcut, ShortcutAction::ToggleVisibility)
    });

    ShortcutStatus {
        reset_registered: reset.is_ok(),
        toggle_registered: toggle.is_ok(),
        reset_error: reset.err(),
        toggle_error: toggle.err(),
    }
}

fn parse_shortcut(accelerator: &str) -> Result<Shortcut, String> {
    let shortcut = Shortcut::from_str(accelerator).map_err(|error| error.to_string())?;
    if (shortcut.mods - Modifiers::SHIFT).is_empty() {
        return Err("A global shortcut requires Command, Control, Alt or Super".into());
    }
    Ok(shortcut)
}

/// Human-readable accelerator for tray menu rows.
pub fn display_shortcut(accelerator: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        accelerator
            .replace("CommandOrControl", "⌘")
            .replace("CommandOrCtrl", "⌘")
            .replace("CmdOrCtrl", "⌘")
            .replace("Control", "⌃")
            .replace("Ctrl", "⌃")
            .replace("Option", "⌥")
            .replace("Alt", "⌥")
            .replace("Shift", "⇧")
            .replace('+', "")
    }
    #[cfg(not(target_os = "macos"))]
    {
        accelerator
            .replace("CommandOrControl", "Ctrl")
            .replace("CommandOrCtrl", "Ctrl")
            .replace("CmdOrCtrl", "Ctrl")
            .replace("Command", "Win")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_shortcuts_cannot_capture_plain_typing() {
        for shortcut in ["R", "Space", "Shift+R", "Shift+Space", "Unknown+R"] {
            assert!(parse_shortcut(shortcut).is_err(), "{shortcut}");
        }
        assert!(parse_shortcut(crate::config::DEFAULT_RESET_SHORTCUT).is_ok());
        assert!(parse_shortcut("Ctrl+Alt+R").is_ok());
        for shortcut in [
            "CommandOrControl+Shift+Up",
            "CommandOrControl+Shift+Comma",
            "Control+Alt+ArrowLeft",
            "Alt+Space",
        ] {
            assert!(parse_shortcut(shortcut).is_ok(), "{shortcut}");
        }
    }

    #[test]
    fn display_shortcut_is_compact_and_keeps_the_key() {
        let rendered = display_shortcut("CommandOrControl+Shift+R");
        assert!(rendered.contains('R'), "rendered: {rendered}");
        assert!(
            !rendered.contains("CommandOrControl"),
            "rendered: {rendered}"
        );
        #[cfg(target_os = "macos")]
        assert_eq!(rendered, "⌘⇧R");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(rendered, "Ctrl+Shift+R");
    }
}
