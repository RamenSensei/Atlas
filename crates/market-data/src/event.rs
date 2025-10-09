//! Unified, venue-agnostic [`MarketEvent`] representation.

use serde::{Deserialize, Serialize};

use book_core::BookUpdate;
use core_types::{Side, Symbol, Timestamp};

/// A normalized market data event.
///
/// Wraps a [`BookUpdate`] (or trade / heartbeat) with cross-venue metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketEvent {
    /// Trading pair.
    pub symbol: Symbol,
    /// Monotonic sequence number assigned by the source (for gap detection).
    pub seq: u64,
    /// Venue-side timestamp.
    pub venue_ts: Timestamp,
    /// Local receive timestamp (used to estimate transport latency/jitter).
    pub local_ts: Timestamp,
    /// Source venue identifier.
    pub venue: VenueId,
    /// Payload.
    pub kind: MarketEventKind,
}

/// Event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MarketEventKind {
    /// Book delta.
    Book(BookUpdate),
    /// Public trade print.
    Trade {
        /// Taker side.
        taker_side: Side,
        /// Trade price.
        price: core_types::Price,
        /// Trade quantity.
        qty: core_types::Qty,
        /// Venue trade id.
        trade_id: u64,
    },
    /// Heartbeat.
    Heartbeat,
}

/// Compact identifier of the originating venue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum VenueId {
    /// Locally synthesized data.
    Synthetic = 0,
    /// Coinbase Exchange.
    Coinbase = 1,
    /// Binance.
    Binance = 2,
    /// ITCH replay.
    Itch = 3,
    /// Unknown / placeholder.
    Unknown = 255,
}

impl std::fmt::Display for VenueId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Synthetic => "synthetic",
            Self::Coinbase => "coinbase",
            Self::Binance => "binance",
            Self::Itch => "itch",
            Self::Unknown => "unknown",
        };
        f.write_str(s)
    }
}
