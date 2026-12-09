//! Suspend time from clocks that are independent of calendar adjustments.

use std::time::Duration;

#[cfg(target_os = "macos")]
pub fn suspended_time() -> Option<Duration> {
    fn read(clock: libc::clockid_t) -> Option<Duration> {
        let mut value = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: value points to a writable timespec for the duration of the call.
        if unsafe { libc::clock_gettime(clock, &mut value) } != 0 {
            return None;
        }
        Some(Duration::new(
            value.tv_sec.try_into().ok()?,
            value.tv_nsec.try_into().ok()?,
        ))
    }

    let awake = read(libc::CLOCK_UPTIME_RAW)?;
    Some(read(libc::CLOCK_MONOTONIC_RAW)?.saturating_sub(awake))
}

#[cfg(windows)]
pub fn suspended_time() -> Option<Duration> {
    use windows_sys::Win32::System::WindowsProgramming::{
        QueryInterruptTimePrecise, QueryUnbiasedInterruptTimePrecise,
    };

    let mut awake = 0;
    let mut total = 0;
    // SAFETY: Both pointers refer to writable u64 values.
    unsafe {
        QueryUnbiasedInterruptTimePrecise(&mut awake);
        QueryInterruptTimePrecise(&mut total);
    }
    Some(Duration::from_nanos(
        total.saturating_sub(awake).saturating_mul(100),
    ))
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn suspended_time() -> Option<Duration> {
    None
}

#[cfg(all(test, any(target_os = "macos", windows)))]
mod tests {
    #[test]
    fn native_suspend_clock_is_available() {
        assert!(super::suspended_time().is_some());
    }
}
