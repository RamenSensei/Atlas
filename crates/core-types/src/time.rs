//! Timestamp types.
//!
//! Provides [`Timestamp`] (nanosecond wall-clock since `UNIX_EPOCH`) for
//! cross-process events, and [`crate::time::Monotonic`] for in-process latency
//! measurement.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A 64-bit nanosecond count.
///
/// Used both as an absolute time (since `UNIX_EPOCH`) and as a duration. The
/// range is `i64::MAX ≈ 292` years.
pub type Nanos = i64;

/// Absolute wall-clock timestamp in nanoseconds since `UNIX_EPOCH`.
///
/// Backed by `SystemTime`, so values may move non-monotonically under NTP
/// adjustment. Use [`crate::time::Monotonic`] for elapsed-time measurement.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
#[repr(transparent)]
pub struct Timestamp(Nanos);

impl Timestamp {
    /// Constructs from a raw nanosecond count.
    #[must_use]
    #[inline]
    pub const fn from_nanos(ns: Nanos) -> Self {
        Self(ns)
    }

    /// Constructs from a millisecond count.
    #[must_use]
    #[inline]
    pub const fn from_millis(ms: i64) -> Self {
        Self(ms.saturating_mul(1_000_000))
    }

    /// Constructs from a second count.
    #[must_use]
    #[inline]
    pub const fn from_secs(s: i64) -> Self {
        Self(s.saturating_mul(1_000_000_000))
    }

    /// Returns the current wall-clock time.
    #[must_use]
    pub fn now() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| {
                nanos_u128_to_i64_saturating(duration.as_nanos())
            });
        Self(nanos)
    }

    /// Returns the raw nanosecond count.
    #[must_use]
    #[inline]
    pub const fn nanos(self) -> Nanos {
        self.0
    }

    /// Returns the timestamp truncated to milliseconds.
    #[must_use]
    #[inline]
    pub const fn millis(self) -> i64 {
        self.0 / 1_000_000
    }

    /// Returns the timestamp truncated to seconds.
    #[must_use]
    #[inline]
    pub const fn secs(self) -> i64 {
        self.0 / 1_000_000_000
    }

    /// Returns `self - earlier`, possibly negative on clock rollback.
    #[must_use]
    #[inline]
    pub const fn diff_nanos(self, earlier: Self) -> Nanos {
        self.0.wrapping_sub(earlier.0)
    }

    /// Returns `true` if `start <= self <= end`.
    #[must_use]
    #[inline]
    pub const fn is_between(self, start: Self, end: Self) -> bool {
        self.0 >= start.0 && self.0 <= end.0
    }

    /// Zero sentinel.
    #[must_use]
    #[inline]
    pub const fn zero() -> Self {
        Self(0)
    }

    /// Returns `true` if zero.
    #[must_use]
    #[inline]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ts_ns={}", self.0)
    }
}

/// In-process monotonic time point, wrapping `std::time::Instant`.
///
/// Suitable for elapsed-time measurement. Not serializable across processes.
#[derive(Debug, Clone, Copy)]
pub struct Monotonic(std::time::Instant);

impl Monotonic {
    /// Returns the current monotonic instant.
    #[must_use]
    pub fn now() -> Self {
        Self(std::time::Instant::now())
    }

    /// Returns the nanoseconds from `earlier` to `self`, negative if reversed.
    #[must_use]
    pub fn elapsed_since(&self, earlier: Self) -> Nanos {
        if let Some(duration) = self.0.checked_duration_since(earlier.0) {
            nanos_u128_to_i64_saturating(duration.as_nanos())
        } else {
            nanos_u128_to_i64_saturating(earlier.0.duration_since(self.0).as_nanos())
                .saturating_neg()
        }
    }

    /// Returns the nanoseconds from `self` to now.
    #[must_use]
    pub fn elapsed_to_now(self) -> Nanos {
        Self::now().elapsed_since(self)
    }
}

fn nanos_u128_to_i64_saturating(nanos: u128) -> Nanos {
    Nanos::try_from(nanos).unwrap_or(Nanos::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_constructors() {
        assert_eq!(Timestamp::from_nanos(123).nanos(), 123);
        assert_eq!(Timestamp::from_millis(1).nanos(), 1_000_000);
        assert_eq!(Timestamp::from_secs(1).nanos(), 1_000_000_000);
    }

    #[test]
    fn timestamp_now_is_positive() {
        let t = Timestamp::now();
        assert!(t.nanos() > 1_700_000_000_000_000_000);
    }

    #[test]
    fn timestamp_diff() {
        let a = Timestamp::from_secs(100);
        let b = Timestamp::from_secs(200);
        assert_eq!(b.diff_nanos(a), 100_000_000_000);
        assert_eq!(a.diff_nanos(b), -100_000_000_000);
    }

    #[test]
    fn timestamp_is_between() {
        let s = Timestamp::from_secs(100);
        let e = Timestamp::from_secs(200);
        let mid = Timestamp::from_secs(150);
        let outside = Timestamp::from_secs(300);
        assert!(mid.is_between(s, e));
        assert!(!outside.is_between(s, e));
    }

    #[test]
    fn timestamp_serde() {
        let t = Timestamp::from_nanos(1_234_567_890);
        let j = serde_json::to_string(&t).unwrap();
        assert_eq!(j, "1234567890");
        let back: Timestamp = serde_json::from_str(&j).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn monotonic_now_is_monotonic() {
        let a = Monotonic::now();
        for _ in 0..1000 {
            std::hint::black_box(0_u64.wrapping_add(1));
        }
        let b = Monotonic::now();
        assert!(b.elapsed_since(a) > 0);
    }

    #[test]
    fn monotonic_elapsed_to_now() {
        let start = Monotonic::now();
        std::thread::sleep(std::time::Duration::from_micros(100));
        let elapsed = start.elapsed_to_now();
        assert!(elapsed >= 100_000);
    }
}
