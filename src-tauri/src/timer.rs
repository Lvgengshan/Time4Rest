//! Pure timer state machine.
//!
//! The engine owns no threads and performs no I/O, which makes every rule in
//! `docs/PLAN.md` directly unit-testable:
//!
//! * elapsed time is driven by a monotonic [`Instant`];
//! * a system suspend longer than the configured threshold starts a fresh
//!   round without inflating the rest count;
//! * a local calendar-day change clears the daily counter;
//! * manual resets inside a three-second debounce window, or before the round has
//!   run for a minute, never increment the counter.

use std::time::{Duration, Instant};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::config::{
    MAX_CYCLE_MINUTES, MAX_SLEEP_RESET_THRESHOLD_SEC, MIN_CYCLE_MINUTES,
    MIN_SLEEP_RESET_THRESHOLD_SEC,
};

/// Minimum elapsed time before a manual reset counts as a rest.
pub const MIN_REST_SECS: u64 = 60;
/// Duplicate manual resets inside this window never count twice.
pub const RESET_DEBOUNCE_SECS: u64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Green,
    Yellow,
    Overtime,
}

/// Snapshot pushed through the `timer:tick` event. Field names and semantics
/// are frozen by `AGENTS.md` §3.3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimerSnapshot {
    pub elapsed_sec: u64,
    pub target_sec: u64,
    pub overtime_sec: u64,
    pub progress: f64,
    pub phase: Phase,
    pub is_overtime: bool,
    pub is_paused: bool,
    pub is_visible: bool,
    pub today_rest_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TickReport {
    pub snapshot: TimerSnapshot,
    pub stats_changed: bool,
    pub date_rolled: bool,
    pub auto_reset: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResetReport {
    pub snapshot: TimerSnapshot,
    pub counted: bool,
    pub debounced: bool,
    pub date_rolled: bool,
    pub stats_changed: bool,
}

/// The phase for an elapsed/target pair. Kept as a free function so boundary
/// behavior is testable without constructing an engine.
pub fn phase_for(elapsed_sec: u64, target_sec: u64) -> Phase {
    let target = target_sec.max(1);
    if elapsed_sec >= target {
        Phase::Overtime
    } else if elapsed_sec.saturating_mul(10) >= target.saturating_mul(6) {
        Phase::Yellow
    } else {
        Phase::Green
    }
}

/// Returns whether a manual reset should increment today's counter.
pub fn reset_counts(elapsed: Duration, last_reset: Option<Instant>, now: Instant) -> bool {
    if elapsed < Duration::from_secs(MIN_REST_SECS) {
        return false;
    }
    match last_reset {
        Some(last) => {
            now.saturating_duration_since(last) >= Duration::from_secs(RESET_DEBOUNCE_SECS)
        }
        None => true,
    }
}

#[derive(Debug, Clone)]
pub struct TimerEngine {
    target: Duration,
    elapsed: Duration,
    last_tick: Instant,
    last_suspended: Option<Duration>,
    last_reset: Option<Instant>,
    paused: bool,
    visible: bool,
    sleep_threshold: Duration,
    today: NaiveDate,
    rest_count: u32,
}

impl TimerEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cycle_minutes: u32,
        sleep_threshold_sec: u64,
        today: NaiveDate,
        now: Instant,
        suspended: Option<Duration>,
        rest_count: u32,
    ) -> Self {
        Self {
            target: Duration::from_secs(
                u64::from(cycle_minutes.clamp(MIN_CYCLE_MINUTES, MAX_CYCLE_MINUTES)) * 60,
            ),
            elapsed: Duration::ZERO,
            last_tick: now,
            last_suspended: suspended,
            last_reset: None,
            paused: false,
            visible: true,
            sleep_threshold: Duration::from_secs(
                sleep_threshold_sec
                    .clamp(MIN_SLEEP_RESET_THRESHOLD_SEC, MAX_SLEEP_RESET_THRESHOLD_SEC),
            ),
            today,
            rest_count,
        }
    }

    /// Advances the engine by the monotonic delta since the previous tick and
    /// checks suspended time and the local calendar day.
    pub fn tick(
        &mut self,
        now: Instant,
        suspended: Option<Duration>,
        today: NaiveDate,
    ) -> TickReport {
        let mut stats_changed = false;
        let mut date_rolled = false;

        if today != self.today {
            self.today = today;
            self.rest_count = 0;
            stats_changed = true;
            date_rolled = true;
        }

        let auto_reset = suspended
            .zip(self.last_suspended)
            .is_some_and(|(current, last)| current.saturating_sub(last) > self.sleep_threshold);
        self.last_suspended = suspended.or(self.last_suspended);

        if auto_reset {
            // A sleep/wake is not a rest: reset the round but never count it.
            self.elapsed = Duration::ZERO;
            self.last_reset = Some(now);
        } else if !self.paused {
            self.elapsed = self
                .elapsed
                .saturating_add(now.saturating_duration_since(self.last_tick));
        }
        self.last_tick = now;

        TickReport {
            snapshot: self.snapshot_for(self.elapsed),
            stats_changed,
            date_rolled,
            auto_reset,
        }
    }

    /// Manual reset used by the tray, shortcut and IPC command. It always
    /// starts a fresh, running round: a previously paused timer is resumed.
    pub fn reset(
        &mut self,
        now: Instant,
        suspended: Option<Duration>,
        today: NaiveDate,
    ) -> ResetReport {
        let tick = self.tick(now, suspended, today);
        let debounced = self.last_reset.is_some_and(|last| {
            now.saturating_duration_since(last) < Duration::from_secs(RESET_DEBOUNCE_SECS)
        });
        let counted =
            self.rest_count < u32::MAX && reset_counts(self.elapsed, self.last_reset, now);

        if counted {
            self.rest_count += 1;
        }

        self.elapsed = Duration::ZERO;
        self.last_reset = Some(now);
        // "Rest now" means the next round starts immediately, even when the
        // user had paused the previous one.
        self.paused = false;

        ResetReport {
            snapshot: self.snapshot_for(Duration::ZERO),
            counted,
            debounced,
            date_rolled: tick.date_rolled,
            stats_changed: tick.stats_changed || counted,
        }
    }

    /// Pauses or resumes without counting paused time. Sub-second time since
    /// the last tick is settled before the transition.
    pub fn toggle_pause(&mut self, now: Instant) {
        if !self.paused {
            self.elapsed = self
                .elapsed
                .saturating_add(now.saturating_duration_since(self.last_tick));
        }
        self.last_tick = now;
        self.paused = !self.paused;
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    pub fn set_cycle_minutes(&mut self, cycle_minutes: u32) {
        self.target = Duration::from_secs(
            u64::from(cycle_minutes.clamp(MIN_CYCLE_MINUTES, MAX_CYCLE_MINUTES)) * 60,
        );
    }

    pub fn set_sleep_threshold_secs(&mut self, seconds: u64) {
        self.sleep_threshold = Duration::from_secs(
            seconds.clamp(MIN_SLEEP_RESET_THRESHOLD_SEC, MAX_SLEEP_RESET_THRESHOLD_SEC),
        );
    }

    pub fn snapshot_at(&self, now: Instant) -> TimerSnapshot {
        let elapsed = if self.paused {
            self.elapsed
        } else {
            self.elapsed
                .saturating_add(now.saturating_duration_since(self.last_tick))
        };
        self.snapshot_for(elapsed)
    }

    fn snapshot_for(&self, elapsed: Duration) -> TimerSnapshot {
        let elapsed_sec = elapsed.as_secs();
        let target_sec = self.target.as_secs().max(1);
        let overtime_sec = elapsed_sec.saturating_sub(target_sec);
        let progress = elapsed_sec as f64 / target_sec as f64;
        let phase = phase_for(elapsed_sec, target_sec);
        TimerSnapshot {
            elapsed_sec,
            target_sec,
            overtime_sec,
            progress,
            phase,
            is_overtime: phase == Phase::Overtime,
            is_paused: self.paused,
            is_visible: self.visible,
            today_rest_count: self.rest_count,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    #[cfg(test)]
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    #[cfg(test)]
    pub fn today(&self) -> NaiveDate {
        self.today
    }

    pub fn rest_count(&self) -> u32 {
        self.rest_count
    }

    #[cfg(test)]
    pub fn target_secs(&self) -> u64 {
        self.target.as_secs()
    }

    #[cfg(test)]
    pub fn elapsed_secs(&self) -> u64 {
        self.elapsed.as_secs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
    }

    struct Harness {
        engine: TimerEngine,
        now: Instant,
        wall: chrono::NaiveDateTime,
        suspended: Duration,
    }

    impl Harness {
        fn new(cycle_minutes: u32, threshold_sec: u64, rest_count: u32) -> Self {
            let now = Instant::now();
            let today = day(2026, 12, 9);
            Self {
                engine: TimerEngine::new(
                    cycle_minutes,
                    threshold_sec,
                    today,
                    now,
                    Some(Duration::ZERO),
                    rest_count,
                ),
                now,
                wall: today.and_hms_opt(12, 0, 0).unwrap(),
                suspended: Duration::ZERO,
            }
        }

        fn advance(&mut self, duration: Duration) {
            self.now += duration;
            self.wall += duration;
        }

        fn advance_secs(&mut self, seconds: u64) {
            self.advance(Duration::from_secs(seconds));
        }

        fn advance_millis(&mut self, millis: u64) {
            self.advance(Duration::from_millis(millis));
        }

        fn tick(&mut self) -> TickReport {
            self.engine
                .tick(self.now, Some(self.suspended), self.wall.date())
        }

        fn tick_after_secs(&mut self, seconds: u64) -> TickReport {
            self.advance_secs(seconds);
            self.tick()
        }

        fn reset(&mut self) -> ResetReport {
            self.engine
                .reset(self.now, Some(self.suspended), self.wall.date())
        }

        fn toggle_pause(&mut self) {
            self.engine.toggle_pause(self.now);
        }

        fn snapshot(&self) -> TimerSnapshot {
            self.engine.snapshot_at(self.now)
        }

        fn set_today(&mut self, date: NaiveDate) {
            self.wall = date.and_time(self.wall.time());
        }

        fn suspend(&mut self, seconds: u64) {
            let sleep = Duration::from_secs(seconds);
            self.wall += sleep;
            self.suspended += sleep;
        }
    }

    #[test]
    fn new_engine_starts_at_zero_and_visible() {
        let harness = Harness::new(45, 300, 0);
        let snapshot = harness.snapshot();
        assert_eq!(snapshot.elapsed_sec, 0);
        assert_eq!(snapshot.target_sec, 2700);
        assert_eq!(snapshot.overtime_sec, 0);
        assert_eq!(snapshot.progress, 0.0);
        assert_eq!(snapshot.phase, Phase::Green);
        assert!(!snapshot.is_overtime);
        assert!(!snapshot.is_paused);
        assert!(snapshot.is_visible);
        assert_eq!(snapshot.today_rest_count, 0);
    }

    #[test]
    fn phase_boundaries_follow_the_contract() {
        assert_eq!(phase_for(0, 300), Phase::Green);
        assert_eq!(phase_for(179, 300), Phase::Green);
        assert_eq!(phase_for(180, 300), Phase::Yellow);
        assert_eq!(phase_for(299, 300), Phase::Yellow);
        assert_eq!(phase_for(300, 300), Phase::Overtime);
        assert_eq!(phase_for(301, 300), Phase::Overtime);
        // Degenerate targets are guarded instead of panicking.
        assert_eq!(phase_for(0, 0), Phase::Green);
        assert_eq!(phase_for(1, 0), Phase::Overtime);
    }

    #[test]
    fn engine_crosses_all_three_phases() {
        let mut harness = Harness::new(5, 300, 0);
        harness.advance_secs(179);
        let snap = harness.tick().snapshot;
        assert_eq!(snap.elapsed_sec, 179);
        assert_eq!(snap.phase, Phase::Green);

        harness.advance_secs(1);
        let snap = harness.tick().snapshot;
        assert_eq!(snap.elapsed_sec, 180);
        assert_eq!(snap.phase, Phase::Yellow);
        assert!((snap.progress - 0.6).abs() < 1e-9);

        harness.advance_secs(119);
        assert_eq!(harness.tick().snapshot.phase, Phase::Yellow);

        harness.advance_secs(1);
        let snap = harness.tick().snapshot;
        assert_eq!(snap.elapsed_sec, 300);
        assert_eq!(snap.overtime_sec, 0);
        assert_eq!(snap.phase, Phase::Overtime);
        assert!(snap.is_overtime);
        assert!((snap.progress - 1.0).abs() < 1e-9);
    }

    #[test]
    fn snapshot_matches_contract_values_at_half_cycle() {
        let mut harness = Harness::new(45, 3600, 3);
        harness.advance_secs(1350);
        let snap = harness.tick().snapshot;
        assert_eq!(snap.elapsed_sec, 1350);
        assert_eq!(snap.target_sec, 2700);
        assert_eq!(snap.overtime_sec, 0);
        assert!((snap.progress - 0.5).abs() < 1e-9);
        assert_eq!(snap.phase, Phase::Green);
        assert!(!snap.is_overtime);
        assert!(!snap.is_paused);
        assert!(snap.is_visible);
        assert_eq!(snap.today_rest_count, 3);

        let value = serde_json::to_value(&snap).expect("serialize snapshot");
        for key in [
            "elapsed_sec",
            "target_sec",
            "overtime_sec",
            "progress",
            "phase",
            "is_overtime",
            "is_paused",
            "is_visible",
            "today_rest_count",
        ] {
            assert!(value.get(key).is_some(), "missing snapshot key: {key}");
        }
        assert_eq!(value["phase"], "green");
    }

    #[test]
    fn monotonic_subsecond_ticks_accumulate() {
        let mut harness = Harness::new(45, 300, 0);
        for _ in 0..4 {
            harness.advance_millis(250);
            harness.tick();
        }
        assert_eq!(harness.snapshot().elapsed_sec, 1);
    }

    #[test]
    fn snapshot_at_includes_time_since_last_tick() {
        let mut harness = Harness::new(45, 300, 0);
        harness.tick();
        harness.advance_millis(1500);
        assert_eq!(harness.snapshot().elapsed_sec, 1);
        assert_eq!(harness.engine.elapsed_secs(), 0);
    }

    #[test]
    fn pause_stops_accumulation_and_resume_does_not_backfill() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(10);
        harness.tick();

        harness.toggle_pause();
        assert!(harness.engine.is_paused());
        harness.advance_secs(100);
        let snap = harness.tick().snapshot;
        assert_eq!(snap.elapsed_sec, 10);
        assert!(snap.is_paused);

        harness.toggle_pause();
        harness.advance_secs(5);
        let snap = harness.tick().snapshot;
        assert_eq!(snap.elapsed_sec, 15);
        assert!(!snap.is_paused);
    }

    #[test]
    fn visibility_is_orthogonal_to_pause() {
        let mut harness = Harness::new(45, 300, 0);
        harness.engine.set_visible(false);
        harness.advance_secs(4);
        let snap = harness.tick().snapshot;
        assert!(!snap.is_visible);
        assert!(!snap.is_paused);
        assert_eq!(snap.elapsed_sec, 4);

        harness.engine.set_visible(true);
        assert!(harness.snapshot().is_visible);
        harness.engine.toggle_pause(harness.now);
        assert!(harness.engine.is_paused());
        assert!(harness.engine.is_visible());
    }

    #[test]
    fn suspend_above_threshold_auto_resets_without_counting() {
        let mut harness = Harness::new(45, 300, 2);
        harness.tick_after_secs(10);
        harness.suspend(301);
        let report = harness.tick();
        assert!(report.auto_reset);
        assert!(!report.stats_changed);
        assert_eq!(report.snapshot.elapsed_sec, 0);
        assert_eq!(report.snapshot.today_rest_count, 2);

        let report = harness.tick_after_secs(1);
        assert!(!report.auto_reset);
        assert_eq!(report.snapshot.elapsed_sec, 1);
    }

    #[test]
    fn suspend_at_threshold_keeps_the_round() {
        let mut harness = Harness::new(45, 300, 0);
        harness.tick_after_secs(1);
        harness.suspend(300);
        let report = harness.tick();
        assert!(!report.auto_reset);
        assert_eq!(report.snapshot.elapsed_sec, 1);
    }

    #[test]
    fn clock_rollback_is_safe_and_does_not_reset_the_round() {
        let mut harness = Harness::new(45, 300, 0);
        harness.tick_after_secs(10);
        harness.wall -= Duration::from_secs(3600);
        harness.advance_secs(10);
        let report = harness.tick();
        assert!(!report.auto_reset);
        assert_eq!(report.snapshot.elapsed_sec, 20);

        harness.advance_secs(5);
        let report = harness.tick();
        assert!(!report.auto_reset);
        assert_eq!(report.snapshot.elapsed_sec, 25);
    }

    #[test]
    fn ten_minute_clock_advance_does_not_reset_the_round() {
        let mut harness = Harness::new(45, 300, 4);
        harness.tick_after_secs(10);
        harness.wall += Duration::from_secs(600);
        let report = harness.tick_after_secs(1);
        assert!(!report.auto_reset);
        assert_eq!(report.snapshot.elapsed_sec, 11);
        assert_eq!(report.snapshot.today_rest_count, 4);
    }

    #[test]
    fn wake_before_manual_reset_does_not_count_the_pre_sleep_round() {
        let mut harness = Harness::new(45, 300, 2);
        harness.tick_after_secs(80);
        harness.suspend(301);
        let report = harness.reset();
        assert!(!report.counted);
        assert_eq!(report.snapshot.today_rest_count, 2);
        assert_eq!(report.snapshot.elapsed_sec, 0);
    }

    #[test]
    fn wake_preserves_paused_and_hidden_state() {
        let mut harness = Harness::new(45, 300, 2);
        harness.tick_after_secs(80);
        harness.toggle_pause();
        harness.engine.set_visible(false);
        harness.suspend(301);
        let report = harness.tick();
        assert!(report.auto_reset);
        assert!(report.snapshot.is_paused);
        assert!(!report.snapshot.is_visible);
        assert_eq!(report.snapshot.elapsed_sec, 0);
        assert_eq!(report.snapshot.today_rest_count, 2);
    }

    #[test]
    fn calendar_day_change_clears_the_daily_count() {
        let mut harness = Harness::new(45, 300, 4);
        harness.wall = day(2026, 12, 9).and_hms_opt(23, 59, 58).unwrap();
        assert_eq!(harness.tick().snapshot.today_rest_count, 4);
        let report = harness.tick_after_secs(4);
        assert!(report.date_rolled);
        assert!(report.stats_changed);
        assert_eq!(report.snapshot.today_rest_count, 0);
        assert_eq!(report.snapshot.elapsed_sec, 4);
        assert_eq!(harness.engine.today(), day(2026, 12, 10));
    }

    #[test]
    fn manual_reset_after_a_minute_counts_as_rest() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(61);
        let report = harness.reset();
        assert!(report.counted);
        assert!(!report.debounced);
        assert!(report.stats_changed);
        assert_eq!(report.snapshot.elapsed_sec, 0);
        assert_eq!(report.snapshot.today_rest_count, 1);
        assert_eq!(report.snapshot.phase, Phase::Green);
    }

    #[test]
    fn manual_reset_resumes_a_paused_round() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(61);
        harness.tick();
        harness.toggle_pause();
        assert!(harness.snapshot().is_paused);

        let report = harness.reset();
        assert!(report.counted);
        assert!(!report.snapshot.is_paused);
        assert_eq!(report.snapshot.elapsed_sec, 0);

        harness.advance_secs(5);
        let snapshot = harness.tick().snapshot;
        assert!(!snapshot.is_paused);
        assert_eq!(snapshot.elapsed_sec, 5);
    }

    #[test]
    fn short_paused_reset_starts_a_new_round_without_counting() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(10);
        harness.tick();
        harness.toggle_pause();
        assert!(harness.snapshot().is_paused);

        let report = harness.reset();
        assert!(!report.counted);
        assert!(!report.snapshot.is_paused);
        assert_eq!(report.snapshot.elapsed_sec, 0);
        assert_eq!(report.snapshot.today_rest_count, 0);

        harness.advance_secs(3);
        assert_eq!(harness.tick().snapshot.elapsed_sec, 3);
    }

    #[test]
    fn manual_reset_below_a_minute_does_not_count() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(59);
        let report = harness.reset();
        assert!(!report.counted);
        assert!(!report.stats_changed);
        assert_eq!(report.snapshot.today_rest_count, 0);
        assert_eq!(report.snapshot.elapsed_sec, 0);
    }

    #[test]
    fn manual_reset_at_exactly_one_minute_counts() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(MIN_REST_SECS);
        let report = harness.reset();
        assert!(report.counted);
        assert_eq!(report.snapshot.today_rest_count, 1);
    }

    #[test]
    fn rapid_resets_do_not_double_count() {
        let mut harness = Harness::new(45, 300, 0);
        harness.advance_secs(61);
        assert!(harness.reset().counted);

        harness.advance_millis(500);
        let report = harness.reset();
        assert!(!report.counted);
        assert!(report.debounced);
        assert_eq!(report.snapshot.today_rest_count, 1);

        harness.advance_secs(61);
        let report = harness.reset();
        assert!(report.counted);
        assert!(!report.debounced);
        assert_eq!(report.snapshot.today_rest_count, 2);
    }

    #[test]
    fn reset_counts_helper_covers_debounce_and_minimum_duration() {
        let now = Instant::now();
        assert!(!reset_counts(Duration::from_secs(59), None, now));
        assert!(reset_counts(Duration::from_secs(60), None, now));
        assert!(reset_counts(
            Duration::from_secs(90),
            Some(now - Duration::from_secs(3)),
            now
        ));
        assert!(!reset_counts(
            Duration::from_secs(90),
            Some(now - Duration::from_secs(1)),
            now
        ));
        assert!(reset_counts(
            Duration::from_secs(90),
            Some(now - Duration::from_secs(4)),
            now
        ));
    }

    #[test]
    fn date_rollover_then_reset_counts_for_the_new_day() {
        let mut harness = Harness::new(45, 300, 5);
        harness.set_today(day(2026, 12, 10));
        harness.advance_secs(61);
        let report = harness.reset();
        assert!(report.date_rolled);
        assert!(report.counted);
        assert_eq!(report.snapshot.today_rest_count, 1);
    }

    #[test]
    fn cycle_updates_are_hot_and_clamped() {
        let mut harness = Harness::new(45, 3600, 0);
        harness.advance_secs(1350);
        harness.tick();
        harness.engine.set_cycle_minutes(60);
        assert_eq!(harness.engine.target_secs(), 3600);
        assert!((harness.snapshot().progress - 0.375).abs() < 1e-9);

        harness.engine.set_cycle_minutes(0);
        assert_eq!(harness.engine.target_secs(), 300);
        assert!(harness.snapshot().is_overtime);
    }

    #[test]
    fn sleep_threshold_is_clamped_in_the_engine() {
        // A threshold of zero is clamped to the documented minimum (60 s).
        let mut harness = Harness::new(45, 0, 0);
        harness.tick_after_secs(1);
        harness.suspend(60);
        let report = harness.tick();
        assert!(!report.auto_reset);
        let report = harness.tick_after_secs(1);
        assert!(!report.auto_reset);

        let mut harness = Harness::new(45, 0, 0);
        harness.tick_after_secs(1);
        harness.suspend(61);
        let report = harness.tick();
        assert!(report.auto_reset);
    }

    #[test]
    fn overtime_snapshot_reports_progress_above_one() {
        let mut harness = Harness::new(5, 3600, 0);
        harness.tick_after_secs(360);
        let snap = harness.snapshot();
        assert_eq!(snap.phase, Phase::Overtime);
        assert!(snap.is_overtime);
        assert_eq!(snap.overtime_sec, 60);
        assert!((snap.progress - 1.2).abs() < 1e-9);
    }

    #[test]
    fn overtime_sec_starts_at_zero_on_target_and_tracks_the_overflow() {
        let mut harness = Harness::new(5, 3600, 0);
        harness.tick_after_secs(300);
        assert_eq!(harness.snapshot().overtime_sec, 0);

        harness.advance_secs(1);
        assert_eq!(harness.tick().snapshot.overtime_sec, 1);

        harness.advance_secs(180);
        assert_eq!(harness.tick().snapshot.overtime_sec, 181);
    }
}
