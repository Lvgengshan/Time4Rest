//! Application-wide shared state.

use std::{
    io,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use chrono::NaiveDate;

use crate::{
    config::AppConfig,
    hotkey::ShortcutStatus,
    storage::{DailyStats, Storage},
    timer::{TimerEngine, TimerSnapshot},
};

pub struct CoreState {
    pub config: AppConfig,
    pub engine: TimerEngine,
    pub shortcut_status: ShortcutStatus,
    storage: Storage,
    pending_stats: Option<DailyStats>,
    shortcut_recording: bool,
}

impl CoreState {
    pub fn begin_shortcut_recording(&mut self, status: ShortcutStatus) {
        self.shortcut_recording = true;
        self.shortcut_status = status;
    }

    pub fn finish_shortcut_recording(&mut self, status: ShortcutStatus) {
        self.shortcut_recording = false;
        self.shortcut_status = status;
    }

    #[cfg(test)]
    pub fn is_shortcut_recording(&self) -> bool {
        self.shortcut_recording
    }

    pub fn update_config(&mut self, config: AppConfig) -> io::Result<()> {
        self.storage.save_config(&config)?;
        self.engine.set_cycle_minutes(config.cycle_minutes);
        self.engine
            .set_sleep_threshold_secs(config.sleep_reset_threshold_sec);
        self.config = config;
        Ok(())
    }

    pub fn advance(
        &mut self,
        now: Instant,
        suspended: Option<Duration>,
        today: NaiveDate,
    ) -> TimerSnapshot {
        let report = self.engine.tick(now, suspended, today);
        self.sync_stats(today, report.stats_changed);
        report.snapshot
    }

    pub fn reset_timer(
        &mut self,
        now: Instant,
        suspended: Option<Duration>,
        today: NaiveDate,
    ) -> TimerSnapshot {
        let report = self.engine.reset(now, suspended, today);
        self.sync_stats(today, report.stats_changed);
        report.snapshot
    }

    fn sync_stats(&mut self, today: NaiveDate, changed: bool) {
        if changed {
            self.pending_stats = Some(DailyStats::new(today, self.engine.rest_count()));
        }
        if let Some(stats) = &self.pending_stats {
            if self.storage.save_stats(stats).is_ok() {
                self.pending_stats = None;
            }
        }
    }
}

pub struct AppState {
    core: Mutex<CoreState>,
}

impl AppState {
    pub fn new(
        config: AppConfig,
        engine: TimerEngine,
        storage: Storage,
        shortcut_status: ShortcutStatus,
    ) -> Self {
        Self {
            core: Mutex::new(CoreState {
                config,
                engine,
                storage,
                shortcut_status,
                pending_stats: None,
                shortcut_recording: false,
            }),
        }
    }

    /// Locks the core state, recovering from a poisoned mutex instead of
    /// propagating a panic to the UI.
    pub fn lock(&self) -> MutexGuard<'_, CoreState> {
        self.core
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{mpsc, Arc, Barrier},
        thread,
    };

    use super::*;

    fn fixture(storage: Storage, now: Instant, today: NaiveDate) -> AppState {
        let config = AppConfig::default();
        let engine = TimerEngine::new(45, 300, today, now, Some(Duration::ZERO), 0);
        AppState::new(config, engine, storage, ShortcutStatus::default())
    }

    #[test]
    fn twenty_resets_in_one_second_count_one_rest_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path());
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let now = Instant::now();
        let state = fixture(storage.clone(), now, today);
        for click in 0..20 {
            let click_time = now + Duration::from_secs(60) + Duration::from_millis(click * 45);
            let snapshot = state
                .lock()
                .reset_timer(click_time, Some(Duration::ZERO), today);
            assert_eq!(snapshot.today_rest_count, 1);
            assert_eq!(snapshot.elapsed_sec, 0);
        }
        assert_eq!(storage.load_stats(today), DailyStats::new(today, 1));
    }

    #[test]
    fn concurrent_config_updates_and_pauses_leave_disk_and_engine_in_sync() {
        let temp = tempfile::tempdir().unwrap();
        let storage = Storage::new(temp.path());
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let state = Arc::new(AppState::new(
            AppConfig::default(),
            TimerEngine::new(45, 300, today, Instant::now(), Some(Duration::ZERO), 0),
            storage.clone(),
            ShortcutStatus::default(),
        ));
        let start = Arc::new(Barrier::new(3));
        let (done, finished) = mpsc::channel();

        let writer_state = Arc::clone(&state);
        let writer_start = Arc::clone(&start);
        let writer_done = done.clone();
        let writer = thread::spawn(move || {
            writer_start.wait();
            for cycle_minutes in 25..65 {
                writer_state
                    .lock()
                    .update_config(AppConfig {
                        cycle_minutes,
                        ..AppConfig::default()
                    })
                    .unwrap();
            }
            writer_done.send(()).unwrap();
        });

        let pause_state = Arc::clone(&state);
        let pause_start = Arc::clone(&start);
        let pauser = thread::spawn(move || {
            pause_start.wait();
            for _ in 0..41 {
                pause_state.lock().engine.toggle_pause(Instant::now());
            }
            done.send(()).unwrap();
        });

        start.wait();
        for _ in 0..2 {
            finished.recv_timeout(Duration::from_secs(5)).unwrap();
        }
        writer.join().unwrap();
        pauser.join().unwrap();

        let core = state.lock();
        assert_eq!(core.config.cycle_minutes, 64);
        assert_eq!(core.config, storage.load_config());
        let snapshot = core.engine.snapshot_at(Instant::now());
        assert_eq!(snapshot.target_sec, 64 * 60);
        assert!(snapshot.is_paused);
        assert_eq!(snapshot.today_rest_count, 0);
    }

    #[test]
    fn config_write_failure_does_not_change_the_live_timer() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path());
        let now = Instant::now();
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let state = fixture(storage.clone(), now, today);
        fs::create_dir(storage.config_path()).unwrap();
        let mut core = state.lock();
        assert!(core
            .update_config(AppConfig {
                cycle_minutes: 25,
                ..AppConfig::default()
            })
            .is_err());
        assert_eq!(core.config, AppConfig::default());
        assert_eq!(core.engine.snapshot_at(now).target_sec, 2700);
    }

    #[test]
    fn shortcut_recording_is_idempotent_and_close_can_force_restore() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path());
        let now = Instant::now();
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let state = fixture(storage, now, today);

        assert!(!state.lock().is_shortcut_recording());
        state
            .lock()
            .begin_shortcut_recording(ShortcutStatus::default());
        state
            .lock()
            .begin_shortcut_recording(ShortcutStatus::default());
        assert!(state.lock().is_shortcut_recording());

        let installed = ShortcutStatus {
            reset_registered: true,
            toggle_registered: true,
            reset_error: None,
            toggle_error: None,
        };
        state.lock().finish_shortcut_recording(installed.clone());
        assert!(!state.lock().is_shortcut_recording());
        assert_eq!(state.lock().shortcut_status, installed);

        // Hiding/closing the panel may run the recovery path more than once.
        state.lock().finish_shortcut_recording(installed.clone());
        assert!(!state.lock().is_shortcut_recording());
        assert_eq!(state.lock().shortcut_status, installed);
    }

    #[test]
    fn pending_stats_retry_and_midnight_is_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::new(dir.path());
        let now = Instant::now();
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        let state = fixture(storage.clone(), now, today);
        let mut core = state.lock();
        let reset_time = now + Duration::from_secs(60);

        fs::create_dir(storage.stats_path()).unwrap();
        let snapshot = core.reset_timer(reset_time, Some(Duration::ZERO), today);
        assert_eq!(snapshot.today_rest_count, 1);
        assert_eq!(storage.load_stats(today).rest_count, 0);

        fs::remove_dir(storage.stats_path()).unwrap();
        core.advance(
            reset_time + Duration::from_secs(1),
            Some(Duration::ZERO),
            today,
        );
        assert_eq!(storage.load_stats(today).rest_count, 1);

        let tomorrow = today.succ_opt().unwrap();
        let snapshot = core.advance(
            reset_time + Duration::from_secs(4),
            Some(Duration::ZERO),
            tomorrow,
        );
        assert_eq!(snapshot.today_rest_count, 0);
        let saved: DailyStats =
            serde_json::from_slice(&fs::read(storage.stats_path()).unwrap()).unwrap();
        assert_eq!(saved, DailyStats::empty_for(tomorrow));
    }
}
