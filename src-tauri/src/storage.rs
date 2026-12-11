//! Atomic local persistence for `config.json` and `stats.json`.
//!
//! Time4Rest is offline by design: persistence is plain files in the OS app
//! data directory. Writes go to a sibling temporary file, are flushed to disk
//! and then renamed over the target so a power loss cannot leave a truncated
//! JSON document behind. Damaged or oversized files are ignored and replaced by
//! safe defaults in memory.

use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
};

use chrono::NaiveDate;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::config::AppConfig;

pub const CONFIG_FILE: &str = "config.json";
pub const STATS_FILE: &str = "stats.json";

/// Files above this size are never parsed; they cannot be legitimate state and
/// reading them would risk a memory spike.
const MAX_STATE_FILE_BYTES: u64 = 1024 * 1024;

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
    pub fn dir(&self) -> &std::path::Path {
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
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
            options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
        }

        let handle = options.open(path).ok()?;
        let metadata = handle.metadata().ok()?;
        if !metadata.is_file() || metadata.len() > MAX_STATE_FILE_BYTES {
            return None;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return None;
            }
        }

        let mut bytes = Vec::new();
        handle
            .take(MAX_STATE_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_STATE_FILE_BYTES
            || bytes.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{')
        {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    fn write_json_atomic<T: Serialize>(&self, file: &str, value: &T) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(value)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        fs::create_dir_all(&self.dir)?;

        let mut temp = tempfile::NamedTempFile::new_in(&self.dir)?;
        temp.write_all(&bytes)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        temp.persist(self.dir.join(file))
            .map_err(|error| error.error)?;

        // Best-effort directory fsync makes the rename itself durable on Unix.
        #[cfg(unix)]
        if let Ok(dir) = fs::File::open(&self.dir) {
            let _ = dir.sync_all();
        }

        Ok(())
    }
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
            "[25]",
            "null",
            r#"{"cycle_minutes":"forty-five"}"#,
            r#"{"cycle_minutes":-1}"#,
            r#"{"thickness_px":-1}"#,
            r#"{"sleep_reset_threshold_sec":-1}"#,
            r#"{"opacity":NaN}"#,
            r#"{"opacity":Infinity}"#,
            r#"{"opacity":-Infinity}"#,
            r#"{"opacity":1e400}"#,
            r#"{"edge":"../../etc/passwd"}"#,
        ] {
            let (_dir, storage) = temp_storage();
            fs::create_dir_all(storage.dir()).expect("create state dir");
            fs::write(storage.config_path(), body).expect("write corrupt config");
            assert_eq!(storage.load_config(), AppConfig::default(), "body: {body}");
            assert_eq!(fs::read_to_string(storage.config_path()).unwrap(), body);
        }
    }

    #[test]
    fn numeric_edge_cases_clamp_on_disk_without_discarding_valid_fields() {
        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).unwrap();
        fs::write(
            storage.config_path(),
            r#"{"cycle_minutes":0,"thickness_px":9999,"opacity":-5,"edge":"bottom"}"#,
        )
        .unwrap();
        let cfg = storage.load_config();
        assert_eq!(cfg.cycle_minutes, 5);
        assert_eq!(cfg.thickness_px, 12);
        assert_eq!(cfg.opacity, 0.15);
        assert_eq!(cfg.edge, crate::config::Edge::Bottom);
        storage.save_config(&cfg).unwrap();
        assert_eq!(storage.load_config(), cfg);
    }

    #[test]
    fn migrating_overtime_effect_preserves_the_rest_of_the_file() {
        use crate::config::{Edge, OvertimeEffect};

        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).unwrap();
        let expected = AppConfig {
            cycle_minutes: 25,
            edge: Edge::Bottom,
            thickness_px: 9,
            opacity: 0.5,
            launch_at_login: true,
            reset_shortcut: "Ctrl+Alt+R".into(),
            toggle_hide_shortcut: "Ctrl+Alt+H".into(),
            sleep_reset_threshold_sec: 600,
            ..AppConfig::default()
        };
        let legacy = serde_json::to_string(&expected)
            .unwrap()
            .replace(r#","overtime_effect":"glow""#, "");
        assert!(!legacy.contains("overtime_effect"));
        let long = format!("\"{}\"", "x".repeat(256 * 1024));
        let nested = format!("{}0{}", "[".repeat(200), "]".repeat(200));
        for effect in [
            None,
            Some(r#""none""#),
            Some("123"),
            Some("1e400"),
            Some(&long),
            Some(&nested),
        ] {
            let mut input = legacy.clone();
            if let Some(value) = effect {
                input.pop();
                input.push_str(&format!(r#","overtime_effect":{value}}}"#));
            }
            fs::write(storage.config_path(), &input).unwrap();
            let loaded = storage.load_config();
            assert_eq!(loaded, expected);
            assert_eq!(fs::read_to_string(storage.config_path()).unwrap(), input);
            storage.save_config(&loaded).unwrap();
            assert_eq!(storage.load_config().overtime_effect, OvertimeEffect::Glow);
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
    fn legacy_and_invalid_overtime_effect_are_compatible_on_disk() {
        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).expect("create state dir");

        fs::write(
            storage.config_path(),
            r#"{"cycle_minutes":25,"edge":"bottom"}"#,
        )
        .expect("write v0.1 config");
        let legacy = storage.load_config();
        assert_eq!(legacy.cycle_minutes, 25);
        assert_eq!(legacy.edge, crate::config::Edge::Bottom);
        assert_eq!(legacy.overtime_effect, crate::config::OvertimeEffect::Glow);

        for invalid in [r#""none""#, "123", "null", "[]", "{}"] {
            fs::write(
                storage.config_path(),
                format!(r#"{{"cycle_minutes":25,"edge":"bottom","overtime_effect":{invalid}}}"#),
            )
            .expect("write invalid effect");
            let cfg = storage.load_config();
            assert_eq!(cfg.cycle_minutes, 25, "input: {invalid}");
            assert_eq!(cfg.edge, crate::config::Edge::Bottom, "input: {invalid}");
            assert_eq!(
                cfg.overtime_effect,
                crate::config::OvertimeEffect::Glow,
                "input: {invalid}"
            );
        }
    }

    #[test]
    fn oversized_config_is_ignored() {
        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).expect("create state dir");
        let mut bytes = br#"{"cycle_minutes":25}"#.to_vec();
        bytes.resize(MAX_STATE_FILE_BYTES as usize, b' ');
        fs::write(storage.config_path(), &bytes).unwrap();
        assert_eq!(storage.load_config().cycle_minutes, 25);
        bytes.push(b' ');
        fs::write(storage.config_path(), &bytes).unwrap();
        assert_eq!(storage.load_config(), AppConfig::default());
        assert_eq!(fs::read(storage.config_path()).unwrap(), bytes);
    }

    #[cfg(unix)]
    #[test]
    fn special_state_files_are_ignored() {
        use std::{
            ffi::CString,
            os::unix::{ffi::OsStrExt, fs::symlink},
        };

        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.dir()).unwrap();
        let other = storage.dir().join("other.json");
        fs::write(&other, r#"{"cycle_minutes":25}"#).unwrap();
        symlink(&other, storage.config_path()).unwrap();
        assert_eq!(storage.load_config(), AppConfig::default());

        let stats_path = CString::new(storage.stats_path().as_os_str().as_bytes()).unwrap();
        // SAFETY: stats_path is a valid NUL-terminated path inside the fixture.
        assert_eq!(unsafe { libc::mkfifo(stats_path.as_ptr(), 0o600) }, 0);
        let today = date(2026, 12, 9);
        assert_eq!(storage.load_stats(today), DailyStats::empty_for(today));
    }

    #[test]
    fn failed_replace_keeps_the_destination_and_cleans_up_the_temp_file() {
        let (_dir, storage) = temp_storage();
        fs::create_dir_all(storage.config_path()).unwrap();
        let existing = storage.config_path().join("existing.txt");
        fs::write(&existing, "keep").unwrap();
        assert!(storage.save_config(&AppConfig::default()).is_err());
        assert_eq!(fs::read_to_string(existing).unwrap(), "keep");
        assert_eq!(fs::read_dir(storage.dir()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn sharing_violation_keeps_previous_config_and_allows_retry() {
        use std::os::windows::fs::OpenOptionsExt;

        let (_dir, storage) = temp_storage();
        let old = AppConfig {
            cycle_minutes: 25,
            ..AppConfig::default()
        };
        let new = AppConfig {
            cycle_minutes: 60,
            ..AppConfig::default()
        };
        storage.save_config(&old).unwrap();
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(storage.config_path())
            .unwrap();
        assert!(storage.save_config(&new).is_err());
        drop(handle);
        assert_eq!(storage.load_config(), old);
        storage.save_config(&new).unwrap();
        assert_eq!(storage.load_config(), new);
        assert_eq!(fs::read_dir(storage.dir()).unwrap().count(), 1);
    }

    #[test]
    fn config_is_written_atomically_and_round_trips() {
        let (_dir, storage) = temp_storage();
        let cfg = AppConfig {
            cycle_minutes: 60,
            edge: crate::config::Edge::Bottom,
            thickness_px: 8,
            opacity: 0.5,
            overtime_effect: crate::config::OvertimeEffect::Snow,
            launch_at_login: true,
            reset_shortcut: "Ctrl+Alt+R".into(),
            toggle_hide_shortcut: "Ctrl+Alt+H".into(),
            sleep_reset_threshold_sec: 600,
        };
        storage.save_config(&cfg).expect("save config");
        assert_eq!(storage.load_config(), cfg);

        assert_eq!(fs::read_dir(storage.dir()).unwrap().count(), 1);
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
