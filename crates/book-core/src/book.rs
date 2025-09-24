//! `OrderBook` trait and the immutable `BookSnapshot` value type.

use serde::{Deserialize, Serialize};

use core_types::{Price, Qty};

use crate::error::BookError;
use crate::level::Level;
use crate::update::BookUpdate;

/// Immutable two-sided snapshot of the top of book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookSnapshot {
    /// Bids in descending price order (best first).
    pub bids: Vec<Level>,
    /// Asks in ascending price order (best first).
    pub asks: Vec<Level>,
}

impl BookSnapshot {
    /// An empty snapshot.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            bids: Vec::new(),
            asks: Vec::new(),
        }
    }

    /// Returns true if both sides are empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bids.is_empty() && self.asks.is_empty()
    }

    /// Top of the bid side.
    #[must_use]
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.first().copied()
    }

    /// Top of the ask side.
    #[must_use]
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.first().copied()
    }
}

/// Common interface implemented by every order book backend.
///
/// Methods are dyn-compatible (object-safe) so `Box<dyn OrderBook>` is usable.
pub trait OrderBook: Send {
    /// Best bid price and total quantity at that price.
    fn best_bid(&self) -> Option<(Price, Qty)>;

    /// Best ask price and total quantity at that price.
    fn best_ask(&self) -> Option<(Price, Qty)>;

    /// `best_ask - best_bid`, or `None` if either side is empty.
    fn spread(&self) -> Option<Price> {
        let bid = self.best_bid()?.0;
        let ask = self.best_ask()?.0;
        Some(ask - bid)
    }

    /// Integer midpoint of the bid and ask, rounded down to a raw unit.
    fn mid_price(&self) -> Option<Price> {
        let bid = self.best_bid()?.0;
        let ask = self.best_ask()?.0;
        Some(Price::new((bid.raw() + ask.raw()) / 2))
    }

    /// Applies an update, returning an error if the update is malformed
    /// (out-of-range price, missing level, etc.).
    fn apply_update(&mut self, update: BookUpdate) -> Result<(), BookError>;

    /// Top-`depth` snapshot of both sides.
    fn snapshot(&self, depth: usize) -> BookSnapshot;

    /// Stable 64-bit checksum suitable for cross-node consistency checks.
    ///
    /// The default implementation hashes the top-50 snapshot.
    fn checksum(&self) -> u64 {
        let snap = self.snapshot(50);
        compute_checksum(&snap)
    }

    /// True if `best_bid >= best_ask` (a crossed book).
    fn is_crossed(&self) -> bool {
        match (self.best_bid(), self.best_ask()) {
            (Some((bid, _)), Some((ask, _))) => bid >= ask,
            _ => false,
        }
    }

    /// Number of bid levels currently resting.
    fn bid_level_count(&self) -> usize;

    /// Number of ask levels currently resting.
    fn ask_level_count(&self) -> usize;
}

/// Stable, fast (non-cryptographic) hash of a `BookSnapshot`.
#[must_use]
pub fn compute_checksum(snap: &BookSnapshot) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = ahash::AHasher::default();
    for level in &snap.bids {
        level.price.raw().hash(&mut h);
        level.qty.raw().hash(&mut h);
    }
    // Separator so that swapping bids/asks changes the hash.
    0xFFFFu64.hash(&mut h);
    for level in &snap.asks {
        level.price.raw().hash(&mut h);
        level.qty.raw().hash(&mut h);
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::impls::BTreeBook;
    use core_types::Side;

    #[test]
    fn empty_book_has_no_best() {
        let b = BTreeBook::new();
        assert_eq!(b.best_bid(), None);
        assert_eq!(b.best_ask(), None);
        assert_eq!(b.spread(), None);
        assert_eq!(b.mid_price(), None);
    }

    #[test]
    fn spread_and_mid() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Set {
            side: Side::Sell,
            price: Price::new(110),
            qty: Qty::new(5),
        })
        .unwrap();
        assert_eq!(b.spread(), Some(Price::new(10)));
        assert_eq!(b.mid_price(), Some(Price::new(105)));
    }

    #[test]
    fn checksum_stable() {
        let snap = BookSnapshot {
            bids: vec![Level::new(Price::new(100), Qty::new(10))],
            asks: vec![Level::new(Price::new(110), Qty::new(5))],
        };
        let a = compute_checksum(&snap);
        let b = compute_checksum(&snap);
        assert_eq!(a, b);
    }

    #[test]
    fn checksum_differs_on_swap() {
        let snap_a = BookSnapshot {
            bids: vec![Level::new(Price::new(100), Qty::new(10))],
            asks: vec![Level::new(Price::new(110), Qty::new(5))],
        };
        let snap_b = BookSnapshot {
            bids: vec![Level::new(Price::new(110), Qty::new(5))],
            asks: vec![Level::new(Price::new(100), Qty::new(10))],
        };
        assert_ne!(compute_checksum(&snap_a), compute_checksum(&snap_b));
    }
}
