//! Time4Rest — silent, local-only desktop rhythm bar.
//!
//! Architecture:
//! * [`timer`] owns the pure state machine;
//! * [`storage`] performs atomic JSON persistence;
//! * [`window`], [`tray`] and [`hotkey`] provide native shell integration;
//! * [`actions`] coordinates transitions, persistence and event emission;
//! * [`commands`] exposes the stable IPC contract from `AGENTS.md`.

mod actions;
mod autostart;
mod clock;
mod commands;
mod config;
mod hotkey;
mod state;
mod storage;
mod timer;
mod tray;
mod window;

use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use chrono::Local;
use tauri::Manager;

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !args.iter().skip(1).any(|arg| arg == "--silent") {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || window::show_settings(&handle));
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .setup(|app| {
            // Tauri panics when a setup callback returns Err.
            if let Err(error) = start(app.handle()) {
                eprintln!("Time4Rest failed to start: {error}");
                app.handle().exit(1);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "settings" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    // Closing the settings panel hides it; the tray keeps the
                    // process (and the rhythm bar) alive. Always finish any
                    // in-flight shortcut recording before hiding.
                    api.prevent_close();
                    actions::restore_global_shortcuts(window.app_handle());
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::get_config,
            commands::update_config,
            commands::reset_timer,
            commands::toggle_pause,
            commands::toggle_visibility,
            commands::hide_settings_window,
            commands::get_shortcut_status,
            commands::set_shortcut_recording,
        ]);

    if let Err(error) = builder.run(tauri::generate_context!()) {
        eprintln!("Time4Rest failed to start: {error}");
        std::process::exit(1);
    }
}

fn start(app: &tauri::AppHandle) -> tauri::Result<()> {
    let storage = storage::Storage::new(app.path().app_data_dir()?);
    let config = storage.load_config();
    let today = Local::now().date_naive();
    let stats = storage.load_stats(today);
    let engine = timer::TimerEngine::new(
        config.cycle_minutes,
        config.sleep_reset_threshold_sec,
        today,
        Instant::now(),
        clock::suspended_time(),
        stats.rest_count,
    );
    app.manage(state::AppState::new(
        config.clone(),
        engine,
        storage,
        hotkey::ShortcutStatus::default(),
    ));

    let snapshot = actions::current_snapshot(app);
    window::setup(app, &config, &snapshot)?;
    tray::setup(app, &snapshot, &config)?;
    window::set_bar_visible(app, true)?;

    let shortcut_status = hotkey::install(app, &config);
    app.state::<state::AppState>().lock().shortcut_status = shortcut_status;
    autostart::apply(app, config.launch_at_login);
    actions::emit_tick(app, &snapshot);

    spawn_tick_thread(app.clone());
    Ok(())
}

fn spawn_tick_thread(app: tauri::AppHandle) {
    let _ = thread::Builder::new()
        .name("time4rest-tick".to_string())
        .spawn(move || {
            let mut next = Instant::now() + Duration::from_secs(1);
            loop {
                let now = Instant::now();
                if next > now {
                    thread::sleep(next - now);
                }
                // Keep the tick and synchronous IPC commands on the same
                // event loop. Wait for each tick so a busy UI cannot queue
                // stale ticks or deadlock on cross-thread menu calls.
                let (done, tick) = mpsc::channel();
                let handle = app.clone();
                if app
                    .run_on_main_thread(move || {
                        actions::tick_once(&handle);
                        let _ = done.send(());
                    })
                    .is_err()
                    || tick.recv().is_err()
                {
                    break;
                }

                next += Duration::from_secs(1);
                let now = Instant::now();
                if next <= now {
                    // The app was suspended or a tick ran long; skip missed
                    // beats instead of bursting several ticks at once.
                    next = now + Duration::from_secs(1);
                }
            }
        });
}
