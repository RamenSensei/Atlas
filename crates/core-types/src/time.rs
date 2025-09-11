//! Timestamp types.
//!
//! Provides [`Timestamp`] (nanosecond wall-clock since `UNIX_EPOCH`) for
//! cross-process events, and [`Monotonic`] for in-process latency measurement.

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
/// adjustment. Use [`Monotonic`] for elapsed-time measurement.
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
        let dur = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before UNIX_EPOCH");
        Self(dur.as_nanos() as i64)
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
        match self.0.checked_duration_since(earlier.0) {
            Some(d) => d.as_nanos() as Nanos,
            None => {
                let neg = earlier.0.duration_since(self.0).as_nanos() as Nanos;
                -neg
            }
        }
    }

    /// Returns the nanoseconds from `self` to now.
    #[must_use]
    pub fn elapsed_to_now(self) -> Nanos {
        Self::now().elapsed_since(self)
    }
}
