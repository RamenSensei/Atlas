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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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
const SEQ_MASK: u64 = 0xFFF; // 12 bits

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
            if self
                .last
                .compare_exchange(prev, new_packed, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                let id = (new_ts << TS_SHIFT)
                    | ((u64::from(self.shard) & SHARD_MASK) << SHARD_SHIFT)
                    | (new_seq & SEQ_MASK);
                return OrderId(id);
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
    u64::try_from(dur.as_millis())
        .unwrap_or(u64::MAX)
        .saturating_sub(EPOCH_MS)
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
        let len = u8::try_from(s.len()).map_err(|_| crate::error::CoreError::InvalidSymbol {
            reason: "client_order_id length must fit in u8",
        })?;
        Ok(Self { bytes, len })
    }

    /// Returns the inner string view.
    ///
    /// # Panics
    ///
    /// Panics only if the internal invariant is broken. Values built through
    /// [`ClientOrderId::new`] are copied from a valid UTF-8 `&str`.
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
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClientOrderId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::new(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn order_id_basic() {
        let id = OrderId::from_raw(0x1234_5678_9ABC_DEF0);
        assert_eq!(id.raw(), 0x1234_5678_9ABC_DEF0);
        assert!(!id.is_null());
        assert!(OrderId::null().is_null());
    }

    #[test]
    fn order_id_pack_unpack() {
        let ts = 1_234_567_u64;
        let shard = 42_u64;
        let seq = 7_u64;
        let raw = (ts << 22) | (shard << 12) | seq;
        let id = OrderId::from_raw(raw);

        assert_eq!(id.timestamp_ms(), ts);
        assert_eq!(id.shard(), 42);
        assert_eq!(id.seq(), 7);
    }

    #[test]
    fn order_id_generator_unique() {
        let gen = OrderIdGenerator::new(1);
        let mut set = HashSet::new();
        for _ in 0..1000 {
            let id = gen.next();
            assert!(set.insert(id), "duplicate OrderId generated");
        }
    }

    #[test]
    fn order_id_generator_monotonic() {
        let gen = OrderIdGenerator::new(1);
        let mut last = gen.next();
        for _ in 0..1000 {
            let cur = gen.next();
            assert!(cur > last, "OrderId not monotonic");
            last = cur;
        }
    }

    #[test]
    #[should_panic(expected = "shard must fit in 10 bits")]
    fn shard_overflow_panics() {
        let _ = OrderIdGenerator::new(1024);
    }

    #[test]
    fn order_id_display_hex() {
        let id = OrderId::from_raw(0xDEAD_BEEF);
        assert_eq!(format!("{id}"), "OID:00000000deadbeef");
    }

    #[test]
    fn client_order_id_roundtrip() {
        let c = ClientOrderId::new("abc-123").unwrap();
        assert_eq!(c.as_str(), "abc-123");
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(json, "\"abc-123\"");
        let back: ClientOrderId = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn client_order_id_rejects_too_long() {
        let s = "a".repeat(33);
        assert!(ClientOrderId::new(&s).is_err());
    }
}
