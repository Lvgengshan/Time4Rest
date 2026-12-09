//! Native window geometry and pass-through behavior for the rhythm bar.
//!
//! The bar is a borderless, transparent, non-focusable, click-through window
//! pinned to the primary display's work area. All sizes are calculated in
//! physical pixels from the monitor scale factor so 125%/150%/200% Windows
//! displays and Retina Macs land on the exact same logical 2–12 px thickness.

use std::sync::Mutex;

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};

use crate::config::{AppConfig, Edge};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
pub struct WindowState {
    last: Mutex<Option<BarRect>>,
}

impl WindowState {
    fn get(&self) -> Option<BarRect> {
        *self
            .last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set(&self, rect: BarRect) {
        *self
            .last
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(rect);
    }
}

/// Pure geometry calculation, kept testable without a running app.
pub fn bar_rect(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    thickness_px: u32,
    edge: Edge,
) -> BarRect {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let height = ((f64::from(thickness_px) * scale).round() as i64)
        .clamp(1, i64::from(work_height.max(1))) as u32;
    let y = match edge {
        Edge::Top => work_y,
        Edge::Bottom => work_y.saturating_add(work_height.saturating_sub(height) as i32),
    };
    BarRect {
        x: work_x,
        y,
        width: work_width,
        height,
    }
}

pub fn setup(app: &AppHandle, config: &AppConfig) -> tauri::Result<()> {
    let _ = app.manage(WindowState::default());

    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory)?;

    if let Some(bar) = app.get_webview_window("bar") {
        let _ = bar.set_shadow(false);
        style_bar(&bar)?;
        #[cfg(target_os = "macos")]
        {
            let _ = bar.set_visible_on_all_workspaces(true);
        }
    }

    apply_bar_config(app, config)?;
    Ok(())
}

/// Recomputes the bar geometry after a config change (edge/thickness).
pub fn apply_bar_config(app: &AppHandle, config: &AppConfig) -> tauri::Result<()> {
    if let Some(rect) = primary_bar_rect(app, config) {
        apply_rect(app, rect)?;
        if let Some(state) = app.try_state::<WindowState>() {
            state.set(rect);
        }
    }
    if let Some(bar) = app.get_webview_window("bar") {
        style_bar(&bar)?;
    }
    Ok(())
}

/// Called once per tick. It only touches native windows when the cached
/// geometry (including monitor size, position and scale) actually changed,
/// which covers resolution and display changes without a dedicated event.
pub fn reposition_if_needed(app: &AppHandle, config: &AppConfig) {
    let Some(rect) = primary_bar_rect(app, config) else {
        return;
    };
    if let Some(state) = app.try_state::<WindowState>() {
        if state.get() == Some(rect) {
            return;
        }
    }
    if apply_rect(app, rect).is_ok() {
        if let Some(state) = app.try_state::<WindowState>() {
            state.set(rect);
        }
    }
}

pub fn set_bar_visible(app: &AppHandle, visible: bool) {
    if let Some(bar) = app.get_webview_window("bar") {
        if visible {
            let _ = style_bar(&bar);
            let _ = bar.show();
        } else {
            let _ = bar.hide();
        }
    }
}

pub fn show_settings(app: &AppHandle) {
    if let Some(settings) = app.get_webview_window("settings") {
        let _ = settings.show();
        let _ = settings.unminimize();
        let _ = settings.set_focus();
    }
}

pub fn hide_settings(app: &AppHandle) {
    if let Some(settings) = app.get_webview_window("settings") {
        let _ = settings.hide();
    }
}

fn primary_bar_rect(app: &AppHandle, config: &AppConfig) -> Option<BarRect> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let area = monitor.work_area();
    Some(bar_rect(
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
        monitor.scale_factor(),
        config.thickness_px,
        config.edge,
    ))
}

fn apply_rect(app: &AppHandle, rect: BarRect) -> tauri::Result<()> {
    let Some(bar) = app.get_webview_window("bar") else {
        return Ok(());
    };
    bar.set_size(PhysicalSize::new(rect.width, rect.height))?;
    bar.set_position(PhysicalPosition::new(rect.x, rect.y))?;
    Ok(())
}

fn style_bar(bar: &tauri::WebviewWindow) -> tauri::Result<()> {
    bar.set_ignore_cursor_events(true)?;
    bar.set_focusable(false)?;
    bar.set_always_on_top(true)?;
    bar.set_skip_taskbar(true)?;
    #[cfg(target_os = "windows")]
    enforce_windows_style(bar)?;
    Ok(())
}

/// Adds the Windows extended styles explicitly. Tauri sets most of them from
/// the window config, but enforcing them here also covers the hot-update path.
#[cfg(target_os = "windows")]
fn enforce_windows_style(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    let hwnd = window.hwnd()?.0;
    let required =
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE;
    unsafe {
        let current = GetWindowLongPtrW(hwnd as _, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd as _, GWL_EXSTYLE, current | required as isize);
        SetWindowPos(
            hwnd as _,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_edge_uses_the_work_area_top() {
        let rect = bar_rect(0, 25, 1920, 1055, 1.0, 4, Edge::Top);
        assert_eq!(
            rect,
            BarRect {
                x: 0,
                y: 25,
                width: 1920,
                height: 4
            }
        );
    }

    #[test]
    fn bottom_edge_sits_inside_the_work_area() {
        let rect = bar_rect(0, 25, 1920, 1055, 1.0, 4, Edge::Bottom);
        assert_eq!(rect.y, 25 + 1055 - 4);
        assert_eq!(rect.height, 4);
    }

    #[test]
    fn scale_factor_is_applied_to_the_thickness() {
        let rect = bar_rect(0, 0, 2880, 1800, 2.0, 4, Edge::Bottom);
        assert_eq!(rect.height, 8);
        assert_eq!(rect.y, 1792);
    }

    #[test]
    fn secondary_monitor_offsets_are_respected() {
        let top = bar_rect(-1920, 200, 1920, 1080, 1.0, 12, Edge::Top);
        assert_eq!(top.y, 200);
        let bottom = bar_rect(-1920, 200, 1920, 1080, 1.0, 12, Edge::Bottom);
        assert_eq!(bottom.y, 200 + 1080 - 12);
    }

    #[test]
    fn absurd_thickness_is_clamped_to_the_work_area() {
        let rect = bar_rect(0, 0, 800, 10, 1.0, 12, Edge::Bottom);
        assert_eq!(rect.height, 10);
        assert_eq!(rect.y, 0);
    }

    #[test]
    fn zero_height_work_area_stays_inside_the_origin() {
        let rect = bar_rect(10, 20, 100, 0, 1.0, 4, Edge::Bottom);
        assert_eq!(rect.y, 20);
        assert_eq!(rect.height, 1);
    }

    #[test]
    fn invalid_scale_falls_back_to_one() {
        let rect = bar_rect(0, 0, 100, 100, f64::NAN, 4, Edge::Top);
        assert_eq!(rect.height, 4);
    }
}
