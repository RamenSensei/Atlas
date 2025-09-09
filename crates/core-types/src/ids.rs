//! Order identifiers.
//!
//! Provides a 64-bit Snowflake-style [`OrderId`] with a lock-free
//! [`OrderIdGenerator`], plus a 32-byte inline [`ClientOrderId`] for FIX tag 11.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

/// Globally unique 64-bit order id.
///
/// Layout (Snowflake-style, time-ordered):
///
/// ```text
/// bit 63 ────────────── 22 ──── 12 ──── 0
///     [   ms timestamp     ][shard][seq ]
///        42 bits             10b   12b
/// ```
///
/// - Timestamp: milliseconds since [`EPOCH_MS`]; 42 bits gives ~139 years.
/// - Shard: machine / instance id (0..1023).
/// - Seq: per-millisecond sequence (0..4095).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[serde(transparent)]
#[repr(transparent)]
pub struct OrderId(u64);

impl OrderId {
    /// Constructs from a raw `u64` (deserialization / tests).
    #[must_use]
    #[inline]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// Returns the raw `u64`.
    #[must_use]
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Null sentinel (zero), meaning "unassigned".
    #[must_use]
    #[inline]
    pub const fn null() -> Self {
        Self(0)
    }

    /// Returns true if this id is null.
    #[must_use]
    #[inline]
    pub const fn is_null(self) -> bool {
        self.0 == 0
    }

    /// Returns the embedded timestamp in milliseconds since [`EPOCH_MS`].
    #[must_use]
    #[inline]
    pub const fn timestamp_ms(self) -> u64 {
        self.0 >> 22
    }

    /// Returns the embedded shard id.
    #[must_use]
    #[inline]
    pub const fn shard(self) -> u16 {
        ((self.0 >> 12) & 0x3FF) as u16
    }

    /// Returns the embedded per-millisecond sequence.
    #[must_use]
    #[inline]
    pub const fn seq(self) -> u16 {
        (self.0 & 0xFFF) as u16
    }
}

impl fmt::Display for OrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OID:{:016x}", self.0)
    }
}

/// Project epoch: 2024-01-01 00:00:00 UTC, in milliseconds.
pub const EPOCH_MS: u64 = 1_704_067_200_000;

const TS_SHIFT: u32 = 22;
const SHARD_SHIFT: u32 = 12;
const SHARD_MASK: u64 = 0x3FF; // 10 bits
const SEQ_MASK: u64 = 0xFFF;   // 12 bits

/// Thread-safe, lock-free [`OrderId`] generator.
///
/// Packs `(last_ts_ms, last_seq)` into a single `AtomicU64` and updates it
/// with a CAS loop. On clock rollback the previous timestamp is reused so
/// monotonicity is preserved.
pub struct OrderIdGenerator {
    shard: u16,
    /// Upper 52 bits store `ts_ms`, lower 12 bits store `seq`.
    last: AtomicU64,
}

impl OrderIdGenerator {
    /// Creates a generator for the given shard.
    ///
    /// # Panics
    ///
    /// Panics if `shard >= 1024` (does not fit in 10 bits).
    #[must_use]
    pub fn new(shard: u16) -> Self {
        assert!(shard < 1024, "shard must fit in 10 bits");
        Self {
            shard,
            last: AtomicU64::new(0),
        }
    }

    /// Returns the next [`OrderId`].
    ///
    /// Uses a relaxed CAS loop. If the per-ms sequence is exhausted, yields
    /// the thread until the next millisecond.
    #[must_use]
    pub fn next(&self) -> OrderId {
        loop {
            let now_ms = current_ms_since_epoch();
            let prev = self.last.load(Ordering::Relaxed);
            let prev_ts = prev >> 12;
            let prev_seq = prev & SEQ_MASK;

            let (new_ts, new_seq) = if now_ms > prev_ts {
                (now_ms, 0)
            } else if prev_seq + 1 < (SEQ_MASK + 1) {
                (prev_ts, prev_seq + 1)
            } else {
                // Sequence exhausted within the current ms; back off.
                std::thread::yield_now();
                continue;
            };

            let new_packed = (new_ts << 12) | new_seq;
            match self.last.compare_exchange(
                prev,
                new_packed,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => {
                    let id = (new_ts << TS_SHIFT)
                        | ((u64::from(self.shard) & SHARD_MASK) << SHARD_SHIFT)
                        | (new_seq & SEQ_MASK);
                    return OrderId(id);
                }
                Err(_) => continue,
            }
        }
    }
}

/// Returns the current wall-clock time as milliseconds since [`EPOCH_MS`].
fn current_ms_since_epoch() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time before UNIX epoch");
    (dur.as_millis() as u64).saturating_sub(EPOCH_MS)
}

/// Client-assigned order id (FIX tag 11).
///
/// Used for idempotent deduplication. Stored inline as up to 32 ASCII bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientOrderId {
    bytes: [u8; 32],
    len: u8,
}

impl ClientOrderId {
    /// Constructs from a string slice (length 1..=32).
    pub fn new(s: &str) -> crate::error::Result<Self> {
        if s.is_empty() || s.len() > 32 {
            return Err(crate::error::CoreError::InvalidSymbol {
                reason: "client_order_id length must be 1..=32",
            });
        }
        let mut bytes = [0u8; 32];
        bytes[..s.len()].copy_from_slice(s.as_bytes());
        Ok(Self {
            bytes,
            len: s.len() as u8,
        })
    }

    /// Returns the inner string view.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize])
            .expect("ClientOrderId must be UTF-8 (validated at construction)")
    }
}

impl fmt::Debug for ClientOrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ClOrdID({})", self.as_str())
    }
}

impl fmt::Display for ClientOrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for ClientOrderId {
    fn serialize<S: serde::Serializer>(
        &self,
        s: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClientOrderId {
    fn deserialize<D: serde::Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::new(&s).map_err(serde::de::Error::custom)
    }
}
