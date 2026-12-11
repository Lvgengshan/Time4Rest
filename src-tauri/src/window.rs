//! Native window geometry and pass-through behavior for the rhythm bar.
//!
//! The bar is a borderless, transparent, non-focusable, click-through window
//! pinned to the primary display's work area. All sizes are calculated in
//! physical pixels from the monitor scale factor so 125%/150%/200% Windows
//! displays and Retina Macs land on the exact same logical 2–12 px thickness.

use std::sync::Mutex;

use tauri::{AppHandle, Manager, Url, WebviewWindowBuilder};

use crate::{
    config::{AppConfig, Edge},
    timer::TimerSnapshot,
};

fn allows_navigation(label: &str, url: &Url, development: bool) -> bool {
    let path = match label {
        "bar" => "/bar.html",
        "settings" => "/settings.html",
        _ => return false,
    };
    if url.path() != path || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match (url.scheme(), url.host_str(), url.port()) {
        ("tauri", Some("localhost"), None) => cfg!(not(windows)),
        ("http" | "https", Some("tauri.localhost"), None) => cfg!(windows),
        ("http", Some("localhost"), Some(1420)) => development,
        _ => false,
    }
}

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

/// Logical height of the transparent overtime particle canvas.
pub const OVERTIME_CANVAS_HEIGHT_PX: u32 = 220;

/// Collapsed bar geometry (kept as the v0.1-compatible entry point).
pub fn bar_rect(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    thickness_px: u32,
    edge: Edge,
) -> BarRect {
    bar_rect_for_height(
        work_x,
        work_y,
        work_width,
        work_height,
        scale_factor,
        thickness_px,
        edge,
    )
}

/// Geometry for a logical height, with the physical DPI conversion and a
/// clamp that keeps even absurd/corrupt values inside the work area.
pub fn bar_rect_for_height(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    height_px: u32,
    edge: Edge,
) -> BarRect {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    let height = ((f64::from(height_px) * scale).round() as i64)
        .clamp(1, i64::from(work_height.max(1))) as u32;
    let y = match edge {
        Edge::Top => work_y,
        Edge::Bottom => (i64::from(work_y) + i64::from(work_height.saturating_sub(height)))
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
    };
    BarRect {
        x: work_x,
        y,
        width: work_width,
        height,
    }
}

/// Geometry for the current timer state. The canvas expands only while the
/// timer is overtime, visible and running; every other state leaves the window
/// at the configured bar thickness.
pub fn bar_rect_for_snapshot(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    config: &AppConfig,
    snapshot: &TimerSnapshot,
) -> BarRect {
    if snapshot.is_overtime && !snapshot.is_paused && snapshot.is_visible {
        bar_rect_for_height(
            work_x,
            work_y,
            work_width,
            work_height,
            scale_factor,
            OVERTIME_CANVAS_HEIGHT_PX,
            config.edge,
        )
    } else {
        bar_rect(
            work_x,
            work_y,
            work_width,
            work_height,
            scale_factor,
            config.thickness_px,
            config.edge,
        )
    }
}

pub fn setup(app: &AppHandle, config: &AppConfig, snapshot: &TimerSnapshot) -> tauri::Result<()> {
    let _ = app.manage(WindowState::default());

    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory)?;

    for window in &app.config().app.windows {
        let label = window.label.clone();
        WebviewWindowBuilder::from_config(app, window)?
            .on_navigation(move |url| allows_navigation(&label, url, tauri::is_dev()))
            .build()?;
    }

    if let Some(rect) = primary_bar_rect(app, config, snapshot) {
        apply_rect(app, rect)?;
        if let Some(state) = app.try_state::<WindowState>() {
            state.set(rect);
        }
    }
    Ok(())
}

/// Called once per tick. It only touches native windows when the cached
/// geometry (including monitor size, position and scale) actually changed,
/// which covers resolution and display changes without a dedicated event.
pub fn reposition_if_needed(app: &AppHandle, config: &AppConfig, snapshot: &TimerSnapshot) {
    let Some(rect) = primary_bar_rect(app, config, snapshot) else {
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

pub fn set_bar_visible(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let bar = app
        .get_webview_window("bar")
        .ok_or_else(|| std::io::Error::other("Rhythm bar window is unavailable"))?;
    set_native_bar_visible(&bar, visible)
}

#[cfg(not(windows))]
fn set_native_bar_visible(bar: &tauri::WebviewWindow, visible: bool) -> tauri::Result<()> {
    if !visible {
        return bar.hide();
    }

    bar.set_ignore_cursor_events(true)?;
    bar.set_focusable(false)?;
    bar.set_always_on_top(true)?;
    bar.set_skip_taskbar(true)?;
    #[cfg(target_os = "macos")]
    {
        show_macos_bar(bar)
    }
    #[cfg(not(target_os = "macos"))]
    {
        bar.show()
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

fn primary_bar_rect(
    app: &AppHandle,
    config: &AppConfig,
    snapshot: &TimerSnapshot,
) -> Option<BarRect> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let area = monitor.work_area();
    Some(bar_rect_for_snapshot(
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
        monitor.scale_factor(),
        config,
        snapshot,
    ))
}

fn apply_rect(app: &AppHandle, rect: BarRect) -> tauri::Result<()> {
    let Some(bar) = app.get_webview_window("bar") else {
        return Ok(());
    };
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
        };

        let hwnd = bar_hwnd(&bar)?;
        ensure_windows_style(hwnd)?;
        let width = i32::try_from(rect.width)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
        let height = i32::try_from(rect.height)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
        // SAFETY: The HWND belongs to a live webview on the event loop.
        if unsafe {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                rect.x,
                rect.y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        bar.set_size(tauri::PhysicalSize::new(rect.width, rect.height))?;
        bar.set_position(tauri::PhysicalPosition::new(rect.x, rect.y))?;
        #[cfg(target_os = "macos")]
        {
            // Geometry changes must not re-enable hit testing or focusability.
            bar.set_ignore_cursor_events(true)?;
            bar.set_focusable(false)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn show_macos_bar(bar: &tauri::WebviewWindow) -> tauri::Result<()> {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior as Behavior};

    // SAFETY: The webview owns its NSWindow, and this function runs on the
    // event loop. Borrow it only while the webview handle is live.
    let window = unsafe { bar.ns_window()?.cast::<NSWindow>().as_ref() }
        .ok_or_else(|| std::io::Error::other("Missing rhythm bar NSWindow"))?;
    let mut behavior = window.collectionBehavior();
    behavior.remove(
        Behavior::MoveToActiveSpace
            | Behavior::Managed
            | Behavior::Transient
            | Behavior::ParticipatesInCycle
            | Behavior::FullScreenPrimary
            | Behavior::FullScreenNone,
    );
    window.setCollectionBehavior(
        behavior
            | Behavior::CanJoinAllSpaces
            | Behavior::Stationary
            | Behavior::FullScreenAuxiliary
            | Behavior::IgnoresCycle,
    );
    window.setIgnoresMouseEvents(true);
    window.orderFrontRegardless();
    Ok(())
}

#[cfg(target_os = "windows")]
fn bar_hwnd(window: &tauri::WebviewWindow) -> tauri::Result<windows_sys::Win32::Foundation::HWND> {
    let hwnd = window.hwnd()?.0 as windows_sys::Win32::Foundation::HWND;
    if hwnd.is_null() {
        return Err(std::io::Error::other("Missing rhythm bar HWND").into());
    }
    Ok(hwnd)
}

#[cfg(target_os = "windows")]
fn ensure_windows_style(hwnd: windows_sys::Win32::Foundation::HWND) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    let required =
        (WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE)
            as isize;
    // SAFETY: The HWND belongs to a live webview on the event loop.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, current | required);
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & required != required {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

/// Tao may show a previously hidden window with SW_SHOW, which activates it.
/// Keep both visibility transitions on the non-activating Win32 path.
#[cfg(windows)]
fn set_native_bar_visible(window: &tauri::WebviewWindow, visible: bool) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    };

    let hwnd = bar_hwnd(window)?;
    ensure_windows_style(hwnd)?;
    let visibility_flags = if visible {
        SWP_SHOWWINDOW | SWP_FRAMECHANGED
    } else {
        SWP_HIDEWINDOW | SWP_NOZORDER
    };
    // SAFETY: The HWND belongs to a live webview on the event loop.
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | visibility_flags;
        if SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timer::Phase;

    fn timer_snapshot(overtime: bool, paused: bool, visible: bool) -> TimerSnapshot {
        TimerSnapshot {
            elapsed_sec: if overtime { 301 } else { 0 },
            target_sec: 300,
            overtime_sec: if overtime { 1 } else { 0 },
            progress: if overtime { 301.0 / 300.0 } else { 0.0 },
            phase: if overtime {
                Phase::Overtime
            } else {
                Phase::Green
            },
            is_overtime: overtime,
            is_paused: paused,
            is_visible: visible,
            today_rest_count: 0,
        }
    }

    #[test]
    fn navigation_stays_in_the_window_asset_or_the_development_server() {
        let allowed = if cfg!(windows) {
            "http://tauri.localhost/bar.html"
        } else {
            "tauri://localhost/bar.html"
        };
        let allowed = Url::parse(allowed).unwrap();
        assert!(allows_navigation("bar", &allowed, false));
        assert!(!allows_navigation("settings", &allowed, false));
        let dev = Url::parse("http://localhost:1420/settings.html").unwrap();
        assert!(allows_navigation("settings", &dev, true));
        assert!(!allows_navigation("settings", &dev, false));
        for url in [
            "https://example.invalid/bar.html",
            "https://tauri.localhost.example.invalid/bar.html",
            "file:///bar.html",
            "http://localhost:80/bar.html",
            "http://name@localhost:1420/bar.html",
        ] {
            assert!(
                !allows_navigation("bar", &Url::parse(url).unwrap(), true),
                "{url}"
            );
        }
    }

    #[test]
    fn mixed_dpi_work_areas_stay_inside_the_selected_monitor() {
        for (scale, height) in [(1.0, 6), (1.25, 8), (1.5, 9), (2.0, 12)] {
            let bottom = bar_rect(-1920, -100, 1920, 1040, scale, 6, Edge::Bottom);
            assert_eq!(bottom.x, -1920);
            assert_eq!(bottom.width, 1920);
            assert_eq!(bottom.height, height);
            assert_eq!(bottom.y + height as i32, 940);
        }
        let huge = bar_rect(0, 2, 100, u32::MAX, 1.0, 4, Edge::Bottom);
        assert_eq!(huge.y, i32::MAX);
    }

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

    #[test]
    fn overtime_canvas_is_220_logical_px_at_every_supported_dpi() {
        assert_eq!(OVERTIME_CANVAS_HEIGHT_PX, 220);
        let top_config = AppConfig::default();
        let bottom_config = AppConfig {
            edge: Edge::Bottom,
            ..AppConfig::default()
        };
        let snapshot = timer_snapshot(true, false, true);
        for (scale, expected_height) in [(1.0, 220), (1.25, 275), (1.5, 330), (2.0, 440)] {
            let top = bar_rect_for_snapshot(0, 25, 1920, 1400, scale, &top_config, &snapshot);
            assert_eq!(top.height, expected_height, "scale {scale}");
            assert_eq!(top.y, 25, "scale {scale}");
            assert_eq!(top.x, 0);
            assert_eq!(top.width, 1920);

            let bottom = bar_rect_for_snapshot(0, 25, 1920, 1400, scale, &bottom_config, &snapshot);
            assert_eq!(bottom.height, expected_height, "scale {scale}");
            assert_eq!(
                bottom.y,
                25 + 1400 - expected_height as i32,
                "scale {scale}"
            );
        }
    }

    #[test]
    fn overtime_canvas_clamps_small_work_areas_and_keeps_negative_offsets() {
        let config = AppConfig::default();
        let snapshot = timer_snapshot(true, false, true);

        let top = bar_rect_for_snapshot(-1920, -100, 1920, 150, 1.0, &config, &snapshot);
        assert_eq!(top.height, 150);
        assert_eq!(top.y, -100);
        assert_eq!(top.x, -1920);

        let tiny = bar_rect_for_snapshot(0, 0, 800, 200, 2.0, &config, &snapshot);
        assert_eq!(tiny.height, 200);
        assert_eq!(tiny.y, 0);
    }

    #[test]
    fn overtime_canvas_anchors_to_the_selected_edge() {
        let snapshot = timer_snapshot(true, false, true);
        let top = bar_rect_for_snapshot(0, 24, 1000, 1000, 1.0, &AppConfig::default(), &snapshot);
        assert_eq!(top.y, 24);

        let bottom_config = AppConfig {
            edge: Edge::Bottom,
            ..AppConfig::default()
        };
        let bottom = bar_rect_for_snapshot(0, 24, 1000, 1000, 1.0, &bottom_config, &snapshot);
        assert_eq!(bottom.y, 24 + 1000 - 220);
        assert_eq!(bottom.height, 220);
    }

    #[test]
    fn collapsed_geometry_wins_when_paused_hidden_or_on_time() {
        let config = AppConfig::default();
        for (overtime, paused, visible) in [
            (false, false, true),
            (true, true, true),
            (true, false, false),
            (true, true, false),
        ] {
            let snapshot = timer_snapshot(overtime, paused, visible);
            let rect = bar_rect_for_snapshot(0, 30, 1920, 1080, 2.0, &config, &snapshot);
            assert_eq!(
                rect.height,
                ((config.thickness_px as f64) * 2.0).round() as u32,
                "overtime={overtime} paused={paused} visible={visible}"
            );
        }
    }
}
