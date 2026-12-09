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
mod commands;
mod config;
mod hotkey;
mod state;
mod storage;
mod timer;
mod tray;
mod window;

use std::{
    thread,
    time::{Duration, Instant, SystemTime},
};

use chrono::Local;
use tauri::Manager;

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_settings(app);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .setup(|app| {
            let handle = app.handle().clone();

            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("time4rest"));
            let storage = storage::Storage::new(data_dir);
            let config = storage.load_config();
            let today = Local::now().date_naive();
            let stats = storage.load_stats(today);

            let engine = timer::TimerEngine::new(
                config.cycle_minutes,
                config.sleep_reset_threshold_sec,
                today,
                Instant::now(),
                SystemTime::now(),
                stats.rest_count,
            );
            app.manage(state::AppState::new(
                config.clone(),
                engine,
                storage,
                hotkey::ShortcutStatus::default(),
            ));

            // Register after the state is managed so an extremely early
            // shortcut cannot observe a missing state object.
            let shortcut_status = hotkey::install(&handle, &config);
            handle.state::<state::AppState>().lock().shortcut_status = shortcut_status;

            window::setup(&handle, &config)?;
            autostart::apply(&handle, config.launch_at_login);

            let snapshot = actions::current_snapshot(&handle);
            tray::setup(&handle, &snapshot, &config)?;
            actions::emit_tick(&handle, &snapshot);

            spawn_tick_thread(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "settings" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    // Closing the settings panel hides it; the tray keeps the
                    // process (and the rhythm bar) alive.
                    api.prevent_close();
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
        ]);

    if let Err(error) = builder.run(tauri::generate_context!()) {
        // Never open a dialog or panic on startup failure; keep the process
        // quiet and leave a diagnostic on stderr for local debugging.
        eprintln!("Time4Rest failed to start: {error}");
    }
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
                actions::tick_once(&app);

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
