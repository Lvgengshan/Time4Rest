//! Persisted user configuration and its hard safety bounds.
//!
//! Every value coming from disk, the settings window or a future IPC caller is
//! passed through [`AppConfig::sanitize`] before it can affect the timer or the
//! native windows. A corrupt file therefore degrades to defaults instead of
//! panicking or producing an unbounded timer.

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

pub const DEFAULT_CYCLE_MINUTES: u32 = 45;
pub const MIN_CYCLE_MINUTES: u32 = 5;
pub const MAX_CYCLE_MINUTES: u32 = 180;

pub const DEFAULT_THICKNESS_PX: u32 = 4;
pub const MIN_THICKNESS_PX: u32 = 2;
pub const MAX_THICKNESS_PX: u32 = 12;

pub const DEFAULT_OPACITY: f64 = 0.85;
pub const MIN_OPACITY: f64 = 0.15;
pub const MAX_OPACITY: f64 = 1.0;

pub const DEFAULT_SLEEP_RESET_THRESHOLD_SEC: u64 = 300;
pub const MIN_SLEEP_RESET_THRESHOLD_SEC: u64 = 60;
pub const MAX_SLEEP_RESET_THRESHOLD_SEC: u64 = 3600;

pub const DEFAULT_RESET_SHORTCUT: &str = "CommandOrControl+Shift+R";
pub const DEFAULT_TOGGLE_HIDE_SHORTCUT: &str = "CommandOrControl+Shift+H";
const MAX_SHORTCUT_LEN: usize = 80;

/// The screen edge the rhythm bar is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Top,
    Bottom,
}

/// Ambient particle effect shown while the timer is overtime.
///
/// Deserialization is intentionally forgiving: v0.1 files have no field at
/// all, and a damaged or future value must never invalidate the rest of the
/// config. Unknown JSON values silently become [`OvertimeEffect::Glow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OvertimeEffect {
    #[default]
    Glow,
    Snow,
    Rain,
}

impl<'de> Deserialize<'de> for OvertimeEffect {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        // Consume the JSON value without interpreting numbers or nested
        // fields. An unsupported value such as 1e400 must only affect this field.
        let value = Box::<RawValue>::deserialize(deserializer)?;
        Ok(
            match serde_json::from_str::<String>(value.get()).as_deref() {
                Ok("snow") => OvertimeEffect::Snow,
                Ok("rain") => OvertimeEffect::Rain,
                _ => OvertimeEffect::Glow,
            },
        )
    }
}

/// Shape persisted to `config.json`, exactly as specified in `AGENTS.md`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub cycle_minutes: u32,
    pub edge: Edge,
    pub thickness_px: u32,
    pub opacity: f64,
    #[serde(default)]
    pub overtime_effect: OvertimeEffect,
    pub launch_at_login: bool,
    pub reset_shortcut: String,
    pub toggle_hide_shortcut: String,
    pub sleep_reset_threshold_sec: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            cycle_minutes: DEFAULT_CYCLE_MINUTES,
            edge: Edge::Top,
            thickness_px: DEFAULT_THICKNESS_PX,
            opacity: DEFAULT_OPACITY,
            overtime_effect: OvertimeEffect::default(),
            launch_at_login: false,
            reset_shortcut: DEFAULT_RESET_SHORTCUT.to_string(),
            toggle_hide_shortcut: DEFAULT_TOGGLE_HIDE_SHORTCUT.to_string(),
            sleep_reset_threshold_sec: DEFAULT_SLEEP_RESET_THRESHOLD_SEC,
        }
    }
}

impl AppConfig {
    /// Clamps every numeric field into its documented range and repairs empty,
    /// oversized or control-character-containing shortcut strings.
    pub fn sanitize(&mut self) {
        self.cycle_minutes = self
            .cycle_minutes
            .clamp(MIN_CYCLE_MINUTES, MAX_CYCLE_MINUTES);
        self.thickness_px = self.thickness_px.clamp(MIN_THICKNESS_PX, MAX_THICKNESS_PX);
        self.opacity = if self.opacity.is_finite() {
            self.opacity.clamp(MIN_OPACITY, MAX_OPACITY)
        } else {
            DEFAULT_OPACITY
        };
        self.sleep_reset_threshold_sec = self
            .sleep_reset_threshold_sec
            .clamp(MIN_SLEEP_RESET_THRESHOLD_SEC, MAX_SLEEP_RESET_THRESHOLD_SEC);
        self.reset_shortcut = sanitize_shortcut(&self.reset_shortcut, DEFAULT_RESET_SHORTCUT);
        self.toggle_hide_shortcut =
            sanitize_shortcut(&self.toggle_hide_shortcut, DEFAULT_TOGGLE_HIDE_SHORTCUT);
    }

    /// Returns a sanitized copy, useful at IPC boundaries.
    pub fn normalized(mut self) -> Self {
        self.sanitize();
        self
    }
}

fn sanitize_shortcut(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_SHORTCUT_LEN
        || trimmed.chars().any(char::is_control)
    {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_contract() {
        let cfg = AppConfig::default();
        assert_eq!(cfg.cycle_minutes, 45);
        assert_eq!(cfg.edge, Edge::Top);
        assert_eq!(cfg.thickness_px, 4);
        assert!((cfg.opacity - 0.85).abs() < f64::EPSILON);
        assert_eq!(cfg.overtime_effect, OvertimeEffect::Glow);
        assert!(!cfg.launch_at_login);
        assert_eq!(cfg.reset_shortcut, "CommandOrControl+Shift+R");
        assert_eq!(cfg.toggle_hide_shortcut, "CommandOrControl+Shift+H");
        assert_eq!(cfg.sleep_reset_threshold_sec, 300);
    }

    #[test]
    fn sanitize_clamps_numeric_fields_to_documented_ranges() {
        let mut cfg = AppConfig {
            cycle_minutes: 0,
            thickness_px: 9999,
            opacity: -5.0,
            sleep_reset_threshold_sec: 1,
            ..AppConfig::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.cycle_minutes, MIN_CYCLE_MINUTES);
        assert_eq!(cfg.thickness_px, MAX_THICKNESS_PX);
        assert!((cfg.opacity - MIN_OPACITY).abs() < f64::EPSILON);
        assert_eq!(cfg.sleep_reset_threshold_sec, MIN_SLEEP_RESET_THRESHOLD_SEC);

        let mut cfg = AppConfig {
            cycle_minutes: 999,
            thickness_px: 0,
            opacity: 5.0,
            sleep_reset_threshold_sec: 999_999,
            ..AppConfig::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.cycle_minutes, MAX_CYCLE_MINUTES);
        assert_eq!(cfg.thickness_px, MIN_THICKNESS_PX);
        assert!((cfg.opacity - MAX_OPACITY).abs() < f64::EPSILON);
        assert_eq!(cfg.sleep_reset_threshold_sec, MAX_SLEEP_RESET_THRESHOLD_SEC);
    }

    #[test]
    fn sanitize_rejects_nan_and_infinity_opacity() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut cfg = AppConfig {
                opacity: bad,
                ..AppConfig::default()
            };
            cfg.sanitize();
            assert!((cfg.opacity - DEFAULT_OPACITY).abs() < f64::EPSILON);
        }
    }

    #[test]
    fn sanitize_repairs_empty_oversized_and_control_shortcuts() {
        let mut cfg = AppConfig {
            reset_shortcut: "   ".into(),
            toggle_hide_shortcut: "x".repeat(200),
            ..AppConfig::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.reset_shortcut, DEFAULT_RESET_SHORTCUT);
        assert_eq!(cfg.toggle_hide_shortcut, DEFAULT_TOGGLE_HIDE_SHORTCUT);

        let mut cfg = AppConfig {
            reset_shortcut: "CommandOrControl+\u{7}".into(),
            ..AppConfig::default()
        };
        cfg.sanitize();
        assert_eq!(cfg.reset_shortcut, DEFAULT_RESET_SHORTCUT);
    }

    #[test]
    fn config_json_round_trips_with_contract_keys() {
        let cfg = AppConfig::default();
        let value = serde_json::to_value(&cfg).expect("serialize config");
        assert_eq!(value["cycle_minutes"], 45);
        assert_eq!(value["edge"], "top");
        assert_eq!(value["thickness_px"], 4);
        assert_eq!(value["opacity"], 0.85);
        assert_eq!(value["overtime_effect"], "glow");
        assert_eq!(value["launch_at_login"], false);
        assert_eq!(value["reset_shortcut"], "CommandOrControl+Shift+R");
        assert_eq!(value["toggle_hide_shortcut"], "CommandOrControl+Shift+H");
        assert_eq!(value["sleep_reset_threshold_sec"], 300);

        let parsed: AppConfig = serde_json::from_value(value).expect("deserialize config");
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let cfg: AppConfig = serde_json::from_str(r#"{"cycle_minutes": 25}"#).expect("partial");
        assert_eq!(cfg.cycle_minutes, 25);
        assert_eq!(cfg.edge, Edge::Top);
        assert_eq!(cfg.thickness_px, DEFAULT_THICKNESS_PX);
        assert_eq!(cfg.overtime_effect, OvertimeEffect::Glow);
        assert_eq!(
            cfg.sleep_reset_threshold_sec,
            DEFAULT_SLEEP_RESET_THRESHOLD_SEC
        );
    }

    #[test]
    fn overtime_effect_accepts_the_three_documented_values() {
        for (raw, expected) in [
            ("glow", OvertimeEffect::Glow),
            ("snow", OvertimeEffect::Snow),
            ("rain", OvertimeEffect::Rain),
        ] {
            let cfg: AppConfig = serde_json::from_str(&format!(
                r#"{{"cycle_minutes":25,"overtime_effect":"{raw}"}}"#
            ))
            .expect("valid effect");
            assert_eq!(cfg.cycle_minutes, 25);
            assert_eq!(cfg.overtime_effect, expected);
        }
    }

    #[test]
    fn old_v0_1_config_without_overtime_effect_defaults_to_glow() {
        let cfg: AppConfig =
            serde_json::from_str(r#"{"cycle_minutes":25,"edge":"bottom"}"#).expect("v0.1 config");
        assert_eq!(cfg.cycle_minutes, 25);
        assert_eq!(cfg.edge, Edge::Bottom);
        assert_eq!(cfg.overtime_effect, OvertimeEffect::Glow);
    }

    #[test]
    fn invalid_overtime_effect_values_fall_back_without_losing_other_fields() {
        for raw in [
            r#""none""#,
            r#""SNOW""#,
            r#""very-long-invalid-value-that-must-not-break-the-config""#,
            "123",
            "-1",
            "1.5",
            "true",
            "null",
            "[]",
            "[1,2]",
            "{}",
            r#"{"nested":"snow"}"#,
        ] {
            let json = format!(r#"{{"cycle_minutes":25,"edge":"bottom","overtime_effect":{raw}}}"#);
            let cfg: AppConfig = serde_json::from_str(&json)
                .unwrap_or_else(|error| panic!("config {json} failed: {error}"));
            assert_eq!(cfg.cycle_minutes, 25, "input: {raw}");
            assert_eq!(cfg.edge, Edge::Bottom, "input: {raw}");
            assert_eq!(cfg.overtime_effect, OvertimeEffect::Glow, "input: {raw}");
        }
    }

    #[test]
    fn overtime_effect_serializes_as_lowercase_contract_strings() {
        for (effect, expected) in [
            (OvertimeEffect::Glow, "glow"),
            (OvertimeEffect::Snow, "snow"),
            (OvertimeEffect::Rain, "rain"),
        ] {
            let cfg = AppConfig {
                overtime_effect: effect,
                ..AppConfig::default()
            };
            let value = serde_json::to_value(cfg).expect("serialize");
            assert_eq!(value["overtime_effect"], expected);
        }
    }
}
