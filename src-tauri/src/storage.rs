//! Atomic local persistence for `config.json` and `stats.json`.
//!
//! Time4Rest is offline by design: persistence is plain files in the OS app
//! data directory. Writes go to a sibling temporary file, are flushed to disk
//! and then renamed over the target so a power loss cannot leave a truncated
//! JSON document behind. Damaged or oversized files are ignored and replaced by
//! safe defaults in memory.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process,
    sync::atomic::{AtomicU64, Ordering},
};

use chrono::NaiveDate;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::config::AppConfig;

pub const CONFIG_FILE: &str = "config.json";
pub const STATS_FILE: &str = "stats.json";

/// Files above this size are never parsed; they cannot be legitimate state and
/// reading them would risk a memory spike.
const MAX_STATE_FILE_BYTES: u64 = 1024 * 1024;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Daily rest counter persisted with the local calendar date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyStats {
    pub date: String,
    pub rest_count: u32,
}

impl DailyStats {
    pub fn new(date: NaiveDate, rest_count: u32) -> Self {
        Self {
            date: format_date(date),
            rest_count,
        }
    }

    pub fn empty_for(date: NaiveDate) -> Self {
        Self::new(date, 0)
    }

    pub fn is_for(&self, date: NaiveDate) -> bool {
        self.date == format_date(date)
    }
}

pub fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

/// File-backed store. The directory is created lazily on first write.
#[derive(Debug, Clone)]
pub struct Storage {
    dir: PathBuf,
}

impl Storage {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    #[cfg(test)]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    #[cfg(test)]
    pub fn config_path(&self) -> PathBuf {
        self.dir.join(CONFIG_FILE)
    }

    #[cfg(test)]
    pub fn stats_path(&self) -> PathBuf {
        self.dir.join(STATS_FILE)
    }

    /// Reads, parses and sanitizes the config. Missing, unreadable, oversized
    /// or malformed files yield [`AppConfig::default`].
    pub fn load_config(&self) -> AppConfig {
        match self.read_json::<AppConfig>(CONFIG_FILE) {
            Some(mut cfg) => {
                cfg.sanitize();
                cfg
            }
            None => AppConfig::default(),
        }
    }

    /// Persists a sanitized snapshot atomically.
    pub fn save_config(&self, config: &AppConfig) -> io::Result<()> {
        let config = config.clone().normalized();
        self.write_json_atomic(CONFIG_FILE, &config)
    }

    /// Loads today's counter. A missing, malformed or stale file resets to
    /// zero for `today`; the stale file is only rewritten on the next save.
    pub fn load_stats(&self, today: NaiveDate) -> DailyStats {
        match self.read_json::<DailyStats>(STATS_FILE) {
            Some(stats) if stats.is_for(today) => stats,
            _ => DailyStats::empty_for(today),
        }
    }

    pub fn save_stats(&self, stats: &DailyStats) -> io::Result<()> {
        self.write_json_atomic(STATS_FILE, stats)
    }

    fn read_json<T: DeserializeOwned>(&self, file: &str) -> Option<T> {
        let path = self.dir.join(file);
        let metadata = fs::metadata(&path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_STATE_FILE_BYTES {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn write_json_atomic<T: Serialize>(&self, file: &str, value: &T) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(value)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        fs::create_dir_all(&self.dir)?;

        let target = self.dir.join(file);
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp = self
            .dir
            .join(format!(".{file}.{}.{sequence}.tmp", process::id()));

        let write_result = (|| -> io::Result<()> {
            let mut handle = fs::File::create(&temp)?;
            handle.write_all(&bytes)?;
            handle.flush()?;
            handle.sync_all()?;
            Ok(())
        })();

        if let Err(error) = write_result {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }

        if let Err(error) = replace_file(&temp, &target) {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }

        // Best-effort directory fsync makes the rename itself durable on Unix.
        #[cfg(unix)]
        if let Ok(dir) = fs::File::open(&self.dir) {
            let _ = dir.sync_all();
        }

        Ok(())
    }
}

#[cfg(windows)]
fn replace_file(temp: &Path, target: &Path) -> io::Result<()> {
    // Windows `MoveFileEx` without REPLACE_EXISTING is not enough here. First
    // try a direct rename, then fall back to remove + rename. The window in
    // which the target is absent is tiny and config writes are rare.
    match fs::rename(temp, target) {
        Ok(()) => Ok(()),
        Err(_) => {
            match fs::remove_file(target) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            fs::rename(temp, target)
        }
    }
}

#[cfg(not(windows))]
fn replace_file(temp: &Path, target: &Path) -> io::Result<()> {
    fs::rename(temp, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    fn temp_storage() -> (tempfile::TempDir, Storage) {
        let dir = tempfile::tempdir().expect("temp dir");
        let storage = Storage::new(dir.path().join("state"));
        (dir, storage)
    }

    #[test]
    fn missing_config_returns_defaults() {
        let (_dir, storage) = temp_storage();
        assert_eq!(storage.load_config(), AppConfig::default());
    }

    #[test]
    fn corrupt_config_falls_back_without_panicking() {
        for body in [
            "",
            "{",
            "not json",
            "[]",
            "null",
            r#"{"cycle_minutes":"forty-five"}"#,
            r#"{"edge":"../../etc/passwd"}"#,
        ] {
            let (_dir, storage) = temp_storage();
            fs::create_dir_all(storage.dir()).expect("create state dir");
            fs::write(storage.config_path(), body).expect("write corrupt config");
            assert_eq!(storage.load_config(), AppConfig::default(), "body: {body}");
        }
    }

    #[test]
    fn out_of_range_config_is_clamped_on_load() {
        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).expect("create state dir");
        fs::write(
            storage.config_path(),
            r#"{
                "cycle_minutes": 9999,
                "edge": "bottom",
                "thickness_px": 0,
                "opacity": -2.5,
                "launch_at_login": true,
                "reset_shortcut": "",
                "toggle_hide_shortcut": "Ctrl+Alt+H",
                "sleep_reset_threshold_sec": 10
            }"#,
        )
        .expect("write config");

        let cfg = storage.load_config();
        assert_eq!(cfg.cycle_minutes, 180);
        assert_eq!(cfg.edge, crate::config::Edge::Bottom);
        assert_eq!(cfg.thickness_px, 2);
        assert!((cfg.opacity - 0.15).abs() < f64::EPSILON);
        assert!(cfg.launch_at_login);
        assert_eq!(cfg.reset_shortcut, "CommandOrControl+Shift+R");
        assert_eq!(cfg.toggle_hide_shortcut, "Ctrl+Alt+H");
        assert_eq!(cfg.sleep_reset_threshold_sec, 60);
    }

    #[test]
    fn oversized_config_is_ignored() {
        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).expect("create state dir");
        fs::write(
            storage.config_path(),
            vec![b' '; (MAX_STATE_FILE_BYTES + 1) as usize],
        )
        .expect("write large config");
        assert_eq!(storage.load_config(), AppConfig::default());
    }

    #[test]
    fn config_is_written_atomically_and_round_trips() {
        let (_dir, storage) = temp_storage();
        let cfg = AppConfig {
            cycle_minutes: 60,
            edge: crate::config::Edge::Bottom,
            thickness_px: 8,
            opacity: 0.5,
            launch_at_login: true,
            reset_shortcut: "Ctrl+Alt+R".into(),
            toggle_hide_shortcut: "Ctrl+Alt+H".into(),
            sleep_reset_threshold_sec: 600,
        };
        storage.save_config(&cfg).expect("save config");
        assert_eq!(storage.load_config(), cfg);

        let leftovers: Vec<_> = fs::read_dir(storage.dir())
            .expect("read state dir")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temporary files leaked: {leftovers:?}"
        );
    }

    #[test]
    fn save_config_sanitizes_before_writing() {
        let (_dir, storage) = temp_storage();
        storage
            .save_config(&AppConfig {
                cycle_minutes: 0,
                ..AppConfig::default()
            })
            .expect("save config");
        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(storage.config_path()).expect("read config"))
                .expect("parse config");
        assert_eq!(raw["cycle_minutes"], 5);
    }

    #[test]
    fn stats_are_reset_when_the_calendar_day_changes() {
        let (_dir, storage) = temp_storage();
        storage
            .save_stats(&DailyStats::new(date(2026, 12, 8), 7))
            .expect("save stats");
        let stats = storage.load_stats(date(2026, 12, 9));
        assert_eq!(stats, DailyStats::empty_for(date(2026, 12, 9)));
    }

    #[test]
    fn stats_survive_a_reload_on_the_same_day() {
        let (_dir, storage) = temp_storage();
        let stats = DailyStats::new(date(2026, 12, 9), 3);
        storage.save_stats(&stats).expect("save stats");
        assert_eq!(storage.load_stats(date(2026, 12, 9)), stats);
    }

    #[test]
    fn corrupt_or_invalid_stats_reset_to_zero() {
        for body in ["", "{", r#"{"date":"not-a-date","rest_count":4}"#] {
            let (_dir, storage) = temp_storage();
            fs::create_dir_all(storage.dir()).expect("create state dir");
            fs::write(storage.stats_path(), body).expect("write corrupt stats");
            assert_eq!(
                storage.load_stats(date(2026, 12, 9)),
                DailyStats::empty_for(date(2026, 12, 9)),
                "body: {body}"
            );
        }
    }

    #[test]
    fn missing_state_directory_is_created_on_save() {
        let dir = tempfile::tempdir().expect("temp dir");
        let storage = Storage::new(dir.path().join("deep").join("nested"));
        storage
            .save_stats(&DailyStats::empty_for(date(2026, 12, 9)))
            .expect("save stats");
        assert!(storage.stats_path().is_file());
    }
}
