//! Native window geometry and pass-through behavior for the rhythm bar.
//!
//! The bar is a borderless, transparent, non-focusable, click-through window
//! pinned to the primary display's work area. AppKit uses screen points and
//! Windows uses physical pixels converted with the primary monitor's DPI.

use tauri::{AppHandle, Manager, Url, WebviewWindowBuilder};

#[cfg(target_os = "macos")]
use objc2::MainThreadMarker;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSScreen, NSWindow};
#[cfg(target_os = "macos")]
use objc2_foundation::NSRect;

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

#[cfg(any(not(target_os = "macos"), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Logical height of the transparent overtime particle canvas.
pub const OVERTIME_CANVAS_HEIGHT_PX: u32 = 220;

fn bar_height(config: &AppConfig, snapshot: &TimerSnapshot) -> u32 {
    if snapshot.is_overtime && !snapshot.is_paused && snapshot.is_visible {
        OVERTIME_CANVAS_HEIGHT_PX
    } else {
        config.thickness_px
    }
}

/// Geometry for a logical height, with the physical DPI conversion and a
/// clamp that keeps even absurd/corrupt values inside the work area.
#[cfg(any(not(target_os = "macos"), test))]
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
    let height = ((f64::from(height_px) * scale).round() as u32)
        .max(1)
        .min(work_height);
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
#[cfg(any(not(target_os = "macos"), test))]
pub fn bar_rect_for_snapshot(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    config: &AppConfig,
    snapshot: &TimerSnapshot,
) -> BarRect {
    bar_rect_for_height(
        work_x,
        work_y,
        work_width,
        work_height,
        scale_factor,
        bar_height(config, snapshot),
        config.edge,
    )
}

pub fn setup(app: &AppHandle, config: &AppConfig, snapshot: &TimerSnapshot) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory)?;

    for window in &app.config().app.windows {
        let label = window.label.clone();
        WebviewWindowBuilder::from_config(app, window)?
            .on_navigation(move |url| allows_navigation(&label, url, tauri::is_dev()))
            .build()?;
    }

    reposition_if_needed(app, config, snapshot)
}

/// Compare the live frame with the current work area. Screen reconfiguration
/// can move the window even when the requested geometry stays the same.
pub fn reposition_if_needed(
    app: &AppHandle,
    config: &AppConfig,
    snapshot: &TimerSnapshot,
) -> tauri::Result<()> {
    let bar = bar_window(app)?;
    #[cfg(target_os = "macos")]
    {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| std::io::Error::other("Screen geometry requires the main thread"))?;
        if let Some(screen) = NSScreen::screens(mtm).firstObject() {
            let area = screen.visibleFrame();
            if area.size.width > 0.0 && area.size.height > 0.0 {
                let frame = macos_bar_frame(area, bar_height(config, snapshot), config.edge);
                let window = macos_window(&bar)?;
                if !window.ignoresMouseEvents() {
                    window.setIgnoresMouseEvents(true);
                }
                if window.frame() != frame {
                    window.setFrame_display_animate(frame, true, false);
                }
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(monitor) = app.primary_monitor()? {
        let area = monitor.work_area();
        if area.size.width > 0 && area.size.height > 0 {
            let rect = bar_rect_for_snapshot(
                area.position.x,
                area.position.y,
                area.size.width,
                area.size.height,
                monitor.scale_factor(),
                config,
                snapshot,
            );
            apply_rect(&bar, rect)?;
        }
    }
    Ok(())
}

pub fn set_bar_visible(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    set_native_bar_visible(&bar_window(app)?, visible)
}

fn bar_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    app.get_webview_window("bar")
        .ok_or_else(|| std::io::Error::other("Rhythm bar window is unavailable").into())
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

#[cfg(target_os = "macos")]
fn macos_bar_frame(mut area: NSRect, height: u32, edge: Edge) -> NSRect {
    let height = f64::from(height).min(area.size.height);
    if edge == Edge::Top {
        area.origin.y += area.size.height - height;
    }
    area.size.height = height;
    area
}

#[cfg(windows)]
fn apply_rect(bar: &tauri::WebviewWindow, rect: BarRect) -> tauri::Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SetWindowPos, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    };

    let hwnd = bar_hwnd(bar)?;
    let (width, height) = i32::try_from(rect.width)
        .and_then(|width| i32::try_from(rect.height).map(|height| (width, height)))
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
    let style_changed = ensure_windows_style(hwnd)?;
    let mut current = windows_sys::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: The HWND is live and current points to writable stack storage.
    if !style_changed
        && unsafe { GetWindowRect(hwnd, &mut current) } != 0
        && current.left == rect.x
        && current.top == rect.y
        && i64::from(current.right) - i64::from(current.left) == i64::from(width)
        && i64::from(current.bottom) - i64::from(current.top) == i64::from(height)
    {
        return Ok(());
    }
    let flags = if style_changed {
        SWP_FRAMECHANGED
    } else {
        SWP_NOZORDER
    };
    // SAFETY: The HWND belongs to a live webview on the event loop.
    if unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.x,
            rect.y,
            width,
            height,
            SWP_NOACTIVATE | flags,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn apply_rect(bar: &tauri::WebviewWindow, rect: BarRect) -> tauri::Result<()> {
    let size = tauri::PhysicalSize::new(rect.width, rect.height);
    let position = tauri::PhysicalPosition::new(rect.x, rect.y);
    if bar.outer_size()? != size {
        bar.set_size(size)?;
    }
    if bar.outer_position()? != position {
        bar.set_position(position)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn macos_window(bar: &tauri::WebviewWindow) -> tauri::Result<&NSWindow> {
    // SAFETY: These calls run on the event loop. The webview owns the
    // NSWindow and the borrow is scoped to the lifetime of its handle.
    unsafe { bar.ns_window()?.cast::<NSWindow>().as_ref() }
        .ok_or_else(|| std::io::Error::other("Missing rhythm bar NSWindow").into())
}

#[cfg(target_os = "macos")]
fn show_macos_bar(bar: &tauri::WebviewWindow) -> tauri::Result<()> {
    use objc2_app_kit::NSWindowCollectionBehavior as Behavior;

    let window = macos_window(bar)?;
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
fn ensure_windows_style(hwnd: windows_sys::Win32::Foundation::HWND) -> tauri::Result<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    let required =
        (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE) as isize;
    // SAFETY: The HWND belongs to a live webview on the event loop.
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if current & required == required {
            // A missing topmost bit is restored by SetWindowPos.
            return Ok(current & WS_EX_TOPMOST as isize == 0);
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, current | required);
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & required != required {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(true)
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
            let bottom = bar_rect_for_height(-1920, -100, 1920, 1040, scale, 6, Edge::Bottom);
            assert_eq!(bottom.x, -1920);
            assert_eq!(bottom.width, 1920);
            assert_eq!(bottom.height, height);
            assert_eq!(bottom.y + height as i32, 940);
        }
        let huge = bar_rect_for_height(0, 2, 100, u32::MAX, 1.0, 4, Edge::Bottom);
        assert_eq!(huge.y, i32::MAX);
    }

    #[test]
    fn top_edge_uses_the_work_area_top() {
        let rect = bar_rect_for_height(0, 25, 1920, 1055, 1.0, 4, Edge::Top);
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
        let rect = bar_rect_for_height(0, 25, 1920, 1055, 1.0, 4, Edge::Bottom);
        assert_eq!(rect.y, 25 + 1055 - 4);
        assert_eq!(rect.height, 4);
    }

    #[test]
    fn scale_factor_is_applied_to_the_thickness() {
        let rect = bar_rect_for_height(0, 0, 2880, 1800, 2.0, 4, Edge::Bottom);
        assert_eq!(rect.height, 8);
        assert_eq!(rect.y, 1792);
    }

    #[test]
    fn secondary_monitor_offsets_are_respected() {
        let top = bar_rect_for_height(-1920, 200, 1920, 1080, 1.0, 12, Edge::Top);
        assert_eq!(top.y, 200);
        let bottom = bar_rect_for_height(-1920, 200, 1920, 1080, 1.0, 12, Edge::Bottom);
        assert_eq!(bottom.y, 200 + 1080 - 12);
    }

    #[test]
    fn absurd_thickness_is_clamped_to_the_work_area() {
        let rect = bar_rect_for_height(0, 0, 800, 10, 1.0, 12, Edge::Bottom);
        assert_eq!(rect.height, 10);
        assert_eq!(rect.y, 0);
    }

    #[test]
    fn zero_height_work_area_stays_inside_the_origin() {
        let rect = bar_rect_for_height(10, 20, 100, 0, 1.0, 4, Edge::Bottom);
        assert_eq!(rect.y, 20);
        assert_eq!(rect.height, 0);
    }

    #[test]
    fn invalid_scale_falls_back_to_one() {
        let rect = bar_rect_for_height(0, 0, 100, 100, f64::NAN, 4, Edge::Top);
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

    #[test]
    fn transitions_keep_both_edges_inside_small_offset_work_areas() {
        for (scale, collapsed) in [(1.0, 4), (1.25, 5), (1.5, 6), (2.0, 8)] {
            for edge in [Edge::Top, Edge::Bottom] {
                let config = AppConfig {
                    edge,
                    ..AppConfig::default()
                };
                let expanded = bar_rect_for_snapshot(
                    -1920,
                    -300,
                    1600,
                    160,
                    scale,
                    &config,
                    &timer_snapshot(true, false, true),
                );
                assert_eq!(
                    expanded,
                    BarRect {
                        x: -1920,
                        y: -300,
                        width: 1600,
                        height: 160
                    }
                );
                let paused = bar_rect_for_snapshot(
                    -1920,
                    -300,
                    1600,
                    160,
                    scale,
                    &config,
                    &timer_snapshot(true, true, true),
                );
                assert_eq!(paused.height, collapsed);
                assert_eq!(
                    paused.y,
                    if edge == Edge::Top {
                        -300
                    } else {
                        -140 - collapsed as i32
                    }
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn appkit_frames_keep_the_same_edge_in_screen_points() {
        use objc2_foundation::{NSPoint, NSSize};

        // AppKit's screen origin is at the lower left and may be fractional.
        let area = NSRect::new(NSPoint::new(-1000.5, -50.5), NSSize::new(960.0, 400.0));
        for height in [4, OVERTIME_CANVAS_HEIGHT_PX] {
            let top = macos_bar_frame(area, height, Edge::Top);
            let bottom = macos_bar_frame(area, height, Edge::Bottom);
            assert_eq!(top.origin.x, area.origin.x);
            assert_eq!(
                top.origin.y + top.size.height,
                area.origin.y + area.size.height
            );
            assert_eq!(bottom.origin, area.origin);
            assert_eq!(top.size, bottom.size);
            assert_eq!(top.size.height, f64::from(height));
        }
        let small = NSRect::new(area.origin, NSSize::new(960.0, 100.0));
        assert_eq!(
            macos_bar_frame(small, OVERTIME_CANVAS_HEIGHT_PX, Edge::Top),
            small
        );
        assert_eq!(
            macos_bar_frame(small, OVERTIME_CANVAS_HEIGHT_PX, Edge::Bottom),
            small
        );
    }
}
