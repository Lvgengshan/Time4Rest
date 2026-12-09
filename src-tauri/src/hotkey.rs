//! Global shortcut registration with silent degradation.
//!
//! Registration failures (another app owns the combination, the accelerator is
//! malformed, ...) are stored in [`ShortcutStatus`] so the settings panel can
//! show a non-intrusive inline hint. Nothing is ever surfaced as a dialog.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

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

/// Replaces every registered shortcut with the accelerators in `config`.
/// Always succeeds from the caller's point of view: failures are reported in
/// the returned status instead of being propagated.
pub fn install(app: &AppHandle, config: &AppConfig) -> ShortcutStatus {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();

    let mut status = ShortcutStatus::default();

    match Shortcut::from_str(&config.reset_shortcut) {
        Ok(shortcut) => {
            let result = manager.on_shortcut(shortcut, |app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    actions::handle_shortcut(app, ShortcutAction::Reset);
                }
            });
            match result {
                Ok(()) => status.reset_registered = true,
                Err(error) => status.reset_error = Some(error.to_string()),
            }
        }
        Err(error) => status.reset_error = Some(error.to_string()),
    }

    match Shortcut::from_str(&config.toggle_hide_shortcut) {
        Ok(shortcut) => {
            let result = manager.on_shortcut(shortcut, |app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    actions::handle_shortcut(app, ShortcutAction::ToggleVisibility);
                }
            });
            match result {
                Ok(()) => status.toggle_registered = true,
                Err(error) => status.toggle_error = Some(error.to_string()),
            }
        }
        Err(error) => status.toggle_error = Some(error.to_string()),
    }

    status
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
