//! `DomainEvent` — the unified system-wide event type for event sourcing.
//! Every state-changing action across market data, orders, risk, and control
//! plane collapses into one of these variants and is wrapped in an
//! [`EventEnvelope`] for sequencing and causal tracking.

use serde::{Deserialize, Serialize};

use book_core::BookUpdate;
use core_types::{
    ClientOrderId, OrderId, Price, Qty, RejectReason, Side, Symbol, TimeInForce, Timestamp,
};
use market_data::MarketEvent;
use matching_engine::{ExecutionReport, Fill, Order};

/// Envelope wrapping a `DomainEvent` with sequencing/causal metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Monotonic, append-only global sequence number.
    pub seq: u64,
    /// Wall-clock timestamp (nanoseconds).
    pub ts: Timestamp,
    /// Parent event's `seq`, if this event was caused by another. `None` for root events.
    pub causation_seq: Option<u64>,
    /// Payload.
    pub event: DomainEvent,
}

impl EventEnvelope {
    /// Build a root envelope (no parent).
    #[must_use]
    pub fn root(seq: u64, ts: Timestamp, event: DomainEvent) -> Self {
        Self {
            seq,
            ts,
            causation_seq: None,
            event,
        }
    }

    /// Build a derived envelope caused by `parent_seq`.
    #[must_use]
    pub fn derived(seq: u64, ts: Timestamp, parent_seq: u64, event: DomainEvent) -> Self {
        Self {
            seq,
            ts,
            causation_seq: Some(parent_seq),
            event,
        }
    }
}

/// Unified system-wide event.
///
/// Variants are ordered by expected frequency: bincode encodes the
/// discriminant as a varint, so high-frequency variants up front save space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DomainEvent {
    // ── Market data (highest frequency) ──
    /// A market data event from a venue feed.
    MarketTick(Box<MarketEvent>),

    // ── Matching ──
    /// Order accepted into the system (post risk).
    OrderPlaced(Box<Order>),
    /// Cancel request.
    OrderCancelRequested {
        /// Target order id.
        order_id: OrderId,
        /// Client id (idempotency).
        client_id: ClientOrderId,
    },
    /// Replace request.
    OrderReplaceRequested {
        /// Previous order id.
        old_order_id: OrderId,
        /// New price.
        new_price: Price,
        /// New quantity.
        new_qty: Qty,
        /// New TIF (optional; usually preserved).
        new_tif: Option<TimeInForce>,
    },
    /// Fill.
    Filled(Fill),
    /// Order lifecycle execution report.
    ExecReport(Box<ExecutionReport>),

    // ── Book state (derived from matching, also stored standalone so replay
    // can skip matching and resume from book directly) ──
    /// Order book mutation.
    BookUpdated {
        /// Symbol.
        symbol: Symbol,
        /// Update payload.
        update: BookUpdate,
    },

    // ── Risk ──
    /// Order rejected by risk.
    OrderRejected {
        /// Triggering order id.
        order_id: OrderId,
        /// Reject reason.
        reason: RejectReason,
        /// Rule that fired.
        rule_id: String,
    },
    /// Kill switch toggled.
    KillSwitchToggled {
        /// New state.
        on: bool,
        /// Operator or automation that toggled it.
        actor: String,
    },

    // ── Positions / PnL ──
    /// Position changed (derived from a fill).
    PositionChanged {
        /// Account id (empty = default).
        account: String,
        /// Symbol.
        symbol: Symbol,
        /// Fill side.
        side: Side,
        /// Fill price.
        price: Price,
        /// Fill quantity.
        qty: Qty,
    },

    // ── Control plane ──
    /// System startup marker (written on every restart, helps replay find
    /// checkpoints).
    SystemStarted {
        /// Build version.
        version: String,
    },
    /// System shutdown marker.
    SystemStopped,
    /// Configuration change.
    ConfigChanged {
        /// Key.
        key: String,
        /// New value (JSON-encoded).
        value: String,
    },
}

/// Stable 64-bit hash of an event stream (ignores wall-clock timestamps).
///
/// Used to verify replay determinism: applying the same events twice must
/// yield the same hash. Note this hashes the **stream**, not the final state;
/// for state equivalence use `BTreeBook::checksum` and friends.
#[must_use]
pub fn hash_event_stream(events: &[EventEnvelope]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for ev in events {
        ev.seq.hash(&mut h);
        // bincode serializes payload to bytes; then hash — platform-stable.
        if let Ok(bytes) = bincode::serialize(&ev.event) {
            bytes.hash(&mut h);
        }
        // Do not hash ts (wall-clock differs across runs).
        ev.causation_seq.hash(&mut h);
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_root_no_parent() {
        let env = EventEnvelope::root(
            1,
            Timestamp::zero(),
            DomainEvent::SystemStarted {
                version: "0.1.0".into(),
            },
        );
        assert_eq!(env.seq, 1);
        assert!(env.causation_seq.is_none());
    }

    #[test]
    fn envelope_derived_has_parent() {
        let env = EventEnvelope::derived(2, Timestamp::zero(), 1, DomainEvent::SystemStopped);
        assert_eq!(env.causation_seq, Some(1));
    }

    #[test]
    fn hash_deterministic() {
        let evs = vec![
            EventEnvelope::root(
                1,
                Timestamp::zero(),
                DomainEvent::SystemStarted {
                    version: "v".into(),
                },
            ),
            EventEnvelope::derived(2, Timestamp::zero(), 1, DomainEvent::SystemStopped),
        ];
        let h1 = hash_event_stream(&evs);
        let h2 = hash_event_stream(&evs);
        assert_eq!(h1, h2);
    }

    #[test]
    fn hash_differs_on_payload_change() {
        let a = vec![EventEnvelope::root(
            1,
            Timestamp::zero(),
            DomainEvent::ConfigChanged {
                key: "a".into(),
                value: "1".into(),
            },
        )];
        let b = vec![EventEnvelope::root(
            1,
            Timestamp::zero(),
            DomainEvent::ConfigChanged {
                key: "a".into(),
                value: "2".into(),
            },
        )];
        assert_ne!(hash_event_stream(&a), hash_event_stream(&b));
    }
}
