//! `BTreeMap`-based order book.
//!
//! Each side is a `BTreeMap<Price, Qty>`. `best_bid` reads `last_key_value`,
//! `best_ask` reads `first_key_value`. Operations are `O(log n)`.

use std::collections::BTreeMap;

use core_types::{Price, Qty, Side};

use crate::book::{BookSnapshot, OrderBook};
use crate::error::BookError;
use crate::level::Level;
use crate::update::BookUpdate;

/// `BTreeMap`-backed order book.
///
/// A simple, correct baseline with `O(log n)` updates and snapshots. Good
/// fit for wide price ranges where the sparsity would penalize a
/// vec-by-tick layout.
#[derive(Debug, Default)]
pub struct BTreeBook {
    /// Bid side, keyed by `Price` in ascending order.
    bids: BTreeMap<Price, Qty>,
    /// Ask side, keyed by `Price` in ascending order.
    asks: BTreeMap<Price, Qty>,
}

impl BTreeBook {
    /// Constructs an empty book.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    fn side_map_mut(&mut self, side: Side) -> &mut BTreeMap<Price, Qty> {
        match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        }
    }
}

impl OrderBook for BTreeBook {
    fn best_bid(&self) -> Option<(Price, Qty)> {
        self.bids.last_key_value().map(|(p, q)| (*p, *q))
    }

    fn best_ask(&self) -> Option<(Price, Qty)> {
        self.asks.first_key_value().map(|(p, q)| (*p, *q))
    }

    fn apply_update(&mut self, update: BookUpdate) -> Result<(), BookError> {
        match update {
            BookUpdate::Set { side, price, qty } => {
                let map = self.side_map_mut(side);
                if qty.is_zero() {
                    // Coinbase convention: Set with qty=0 deletes the level.
                    map.remove(&price);
                } else {
                    map.insert(price, qty);
                }
            }
            BookUpdate::Delete { side, price } => {
                self.side_map_mut(side).remove(&price);
            }
            BookUpdate::Add { side, price, qty } => {
                self.side_map_mut(side)
                    .entry(price)
                    .and_modify(|q| *q += qty)
                    .or_insert(qty);
            }
            BookUpdate::Reduce { side, price, qty } => {
                let map = self.side_map_mut(side);
                if let Some(existing) = map.get_mut(&price) {
                    if *existing > qty {
                        *existing -= qty;
                    } else {
                        map.remove(&price);
                    }
                }
                // Missing level is a no-op (Reduce is idempotent).
            }
            BookUpdate::Trade { .. } => {
                // Trades do not modify book state.
            }
            BookUpdate::Clear => {
                self.bids.clear();
                self.asks.clear();
            }
            BookUpdate::Snapshot { bids, asks } => {
                self.bids.clear();
                self.asks.clear();
                self.bids.extend(bids);
                self.asks.extend(asks);
            }
        }
        Ok(())
    }

    fn snapshot(&self, depth: usize) -> BookSnapshot {
        let bids = self
            .bids
            .iter()
            .rev()
            .take(depth)
            .map(|(p, q)| Level::new(*p, *q))
            .collect();
        let asks = self
            .asks
            .iter()
            .take(depth)
            .map(|(p, q)| Level::new(*p, *q))
            .collect();
        BookSnapshot { bids, asks }
    }

    fn bid_level_count(&self) -> usize {
        self.bids.len()
    }

    fn ask_level_count(&self) -> usize {
        self.asks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn p(n: i64) -> Price {
        Price::new(n)
    }
    fn q(n: i64) -> Qty {
        Qty::new(n)
    }

    #[test]
    fn empty() {
        let b = BTreeBook::new();
        assert_eq!(b.best_bid(), None);
        assert_eq!(b.best_ask(), None);
        assert_eq!(b.bid_level_count(), 0);
    }

    #[test]
    fn add_bid_ask() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(100),
            qty: q(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Set {
            side: Side::Sell,
            price: p(110),
            qty: q(5),
        })
        .unwrap();
        assert_eq!(b.best_bid(), Some((p(100), q(10))));
        assert_eq!(b.best_ask(), Some((p(110), q(5))));
        assert_eq!(b.spread(), Some(p(10)));
    }

    #[test]
    fn set_zero_equals_delete() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(100),
            qty: q(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(100),
            qty: q(0),
        })
        .unwrap();
        assert_eq!(b.bid_level_count(), 0);
    }

    #[test]
    fn add_then_reduce() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Add {
            side: Side::Buy,
            price: p(100),
            qty: q(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Add {
            side: Side::Buy,
            price: p(100),
            qty: q(5),
        })
        .unwrap();
        assert_eq!(b.best_bid(), Some((p(100), q(15))));

        b.apply_update(BookUpdate::Reduce {
            side: Side::Buy,
            price: p(100),
            qty: q(3),
        })
        .unwrap();
        assert_eq!(b.best_bid(), Some((p(100), q(12))));
    }

    #[test]
    fn reduce_to_zero_deletes() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Add {
            side: Side::Buy,
            price: p(100),
            qty: q(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Reduce {
            side: Side::Buy,
            price: p(100),
            qty: q(20),
        })
        .unwrap();
        assert_eq!(b.bid_level_count(), 0);
    }

    #[test]
    fn snapshot_correct_order() {
        let mut b = BTreeBook::new();
        for px in [100, 200, 150] {
            b.apply_update(BookUpdate::Set {
                side: Side::Buy,
                price: p(px),
                qty: q(1),
            })
            .unwrap();
        }
        for px in [400, 300, 350] {
            b.apply_update(BookUpdate::Set {
                side: Side::Sell,
                price: p(px),
                qty: q(1),
            })
            .unwrap();
        }
        let s = b.snapshot(10);
        assert_eq!(s.bids[0].price.raw(), 200);
        assert_eq!(s.bids[1].price.raw(), 150);
        assert_eq!(s.bids[2].price.raw(), 100);
        assert_eq!(s.asks[0].price.raw(), 300);
        assert_eq!(s.asks[1].price.raw(), 350);
        assert_eq!(s.asks[2].price.raw(), 400);
    }

    #[test]
    fn clear() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(100),
            qty: q(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Clear).unwrap();
        assert_eq!(b.bid_level_count(), 0);
    }

    #[test]
    fn snapshot_replace() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(100),
            qty: q(10),
        })
        .unwrap();
        b.apply_update(BookUpdate::Snapshot {
            bids: vec![(p(200), q(20)), (p(150), q(15))],
            asks: vec![(p(250), q(5))],
        })
        .unwrap();
        assert_eq!(b.best_bid(), Some((p(200), q(20))));
        assert_eq!(b.best_ask(), Some((p(250), q(5))));
    }

    #[test]
    fn crossed_detection() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(200),
            qty: q(1),
        })
        .unwrap();
        b.apply_update(BookUpdate::Set {
            side: Side::Sell,
            price: p(150),
            qty: q(1),
        })
        .unwrap();
        assert!(b.is_crossed());
    }
}
