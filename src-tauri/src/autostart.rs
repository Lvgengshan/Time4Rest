//! Launch-at-login synchronization.
//!
//! The plugin may fail (unsigned development build, restricted environment);
//! failure is deliberately silent and only leaves the OS state unchanged.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

pub fn apply(app: &AppHandle, enabled: bool) {
    let autolaunch = app.autolaunch();
    if let Ok(current) = autolaunch.is_enabled() {
        if current == enabled {
            return;
        }
    }
    let _ = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
}
