//! `HashMap` + `BinaryHeap` order book.
//!
//! Kept as a deliberate anti-pattern reference: lazy deletion in the heap
//! and an extra allocation make this slower than the `BTreeMap` backend in
//! practice. Useful for benchmark comparisons.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use core_types::{Price, Qty, Side};

use crate::book::{BookSnapshot, OrderBook};
use crate::error::BookError;
use crate::level::Level;
use crate::update::BookUpdate;

/// `HashMap` + `BinaryHeap` order book.
///
/// Heap entries are lazily invalidated: deletions only remove from the
/// `HashMap`, leaving stale prices in the heap until the top is consulted.
/// `best_bid` falls back to a linear scan when the heap top is stale.
#[derive(Debug, Default)]
pub struct HashHeapBook {
    /// Price -> qty lookup for the bid side.
    bid_qty: HashMap<Price, Qty>,
    /// Price -> qty lookup for the ask side.
    ask_qty: HashMap<Price, Qty>,
    /// Max-heap of bid prices.
    bid_heap: BinaryHeap<Price>,
    /// Min-heap of ask prices (using `Reverse`).
    ask_heap: BinaryHeap<Reverse<Price>>,
}

impl HashHeapBook {
    /// Constructs an empty book.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pops stale entries from the top of the bid heap.
    fn clean_bid_top(&mut self) {
        while let Some(top) = self.bid_heap.peek() {
            if self.bid_qty.contains_key(top) {
                return;
            }
            self.bid_heap.pop();
        }
    }

    fn clean_ask_top(&mut self) {
        while let Some(Reverse(top)) = self.ask_heap.peek() {
            if self.ask_qty.contains_key(top) {
                return;
            }
            self.ask_heap.pop();
        }
    }
}

impl OrderBook for HashHeapBook {
    fn best_bid(&self) -> Option<(Price, Qty)> {
        let top = self.bid_heap.peek().copied()?;
        if let Some(qty) = self.bid_qty.get(&top) {
            return Some((top, *qty));
        }
        // Heap top is stale; fall back to an O(n) scan.
        self.bid_qty
            .iter()
            .max_by_key(|(p, _)| **p)
            .map(|(p, q)| (*p, *q))
    }

    fn best_ask(&self) -> Option<(Price, Qty)> {
        let Reverse(top) = self.ask_heap.peek().copied()?;
        if let Some(qty) = self.ask_qty.get(&top) {
            return Some((top, *qty));
        }
        self.ask_qty
            .iter()
            .min_by_key(|(p, _)| **p)
            .map(|(p, q)| (*p, *q))
    }

    fn apply_update(&mut self, update: BookUpdate) -> Result<(), BookError> {
        match update {
            BookUpdate::Set { side, price, qty } => {
                if qty.is_zero() {
                    match side {
                        Side::Buy => {
                            self.bid_qty.remove(&price);
                        }
                        Side::Sell => {
                            self.ask_qty.remove(&price);
                        }
                    }
                } else {
                    match side {
                        Side::Buy => {
                            if self.bid_qty.insert(price, qty).is_none() {
                                self.bid_heap.push(price);
                            }
                        }
                        Side::Sell => {
                            if self.ask_qty.insert(price, qty).is_none() {
                                self.ask_heap.push(Reverse(price));
                            }
                        }
                    }
                }
            }
            BookUpdate::Delete { side, price } => match side {
                Side::Buy => {
                    self.bid_qty.remove(&price);
                }
                Side::Sell => {
                    self.ask_qty.remove(&price);
                }
            },
            BookUpdate::Add { side, price, qty } => match side {
                Side::Buy => {
                    let entry = self.bid_qty.entry(price);
                    let inserted = matches!(entry, std::collections::hash_map::Entry::Vacant(_));
                    *entry.or_insert(Qty::zero()) += qty;
                    if inserted {
                        self.bid_heap.push(price);
                    }
                }
                Side::Sell => {
                    let entry = self.ask_qty.entry(price);
                    let inserted = matches!(entry, std::collections::hash_map::Entry::Vacant(_));
                    *entry.or_insert(Qty::zero()) += qty;
                    if inserted {
                        self.ask_heap.push(Reverse(price));
                    }
                }
            },
            BookUpdate::Reduce { side, price, qty } => {
                let map = match side {
                    Side::Buy => &mut self.bid_qty,
                    Side::Sell => &mut self.ask_qty,
                };
                if let Some(cur) = map.get_mut(&price) {
                    if *cur > qty {
                        *cur -= qty;
                    } else {
                        map.remove(&price);
                    }
                }
            }
            BookUpdate::Trade { .. } => {}
            BookUpdate::Clear => {
                self.bid_qty.clear();
                self.ask_qty.clear();
                self.bid_heap.clear();
                self.ask_heap.clear();
            }
            BookUpdate::Snapshot { bids, asks } => {
                self.bid_qty.clear();
                self.ask_qty.clear();
                self.bid_heap.clear();
                self.ask_heap.clear();
                for (p, q) in bids {
                    self.bid_qty.insert(p, q);
                    self.bid_heap.push(p);
                }
                for (p, q) in asks {
                    self.ask_qty.insert(p, q);
                    self.ask_heap.push(Reverse(p));
                }
            }
        }
        // Eagerly clean heap tops so `best_*` rarely takes the slow path.
        self.clean_bid_top();
        self.clean_ask_top();
        Ok(())
    }

    fn snapshot(&self, depth: usize) -> BookSnapshot {
        let mut bids: Vec<(Price, Qty)> = self
            .bid_qty
            .iter()
            .map(|(p, q)| (*p, *q))
            .collect();
        bids.sort_unstable_by(|a, b| b.0.cmp(&a.0));
        bids.truncate(depth);

        let mut asks: Vec<(Price, Qty)> = self
            .ask_qty
            .iter()
            .map(|(p, q)| (*p, *q))
            .collect();
        asks.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        asks.truncate(depth);

        BookSnapshot {
            bids: bids.into_iter().map(|(p, q)| Level::new(p, q)).collect(),
            asks: asks.into_iter().map(|(p, q)| Level::new(p, q)).collect(),
        }
    }

    fn bid_level_count(&self) -> usize {
        self.bid_qty.len()
    }

    fn ask_level_count(&self) -> usize {
        self.ask_qty.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let mut b = HashHeapBook::new();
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
        assert_eq!(b.best_bid(), Some((Price::new(100), Qty::new(10))));
        assert_eq!(b.best_ask(), Some((Price::new(110), Qty::new(5))));
    }

    #[test]
    fn delete_top_falls_back() {
        let mut b = HashHeapBook::new();
        for px in [100, 200, 300] {
            b.apply_update(BookUpdate::Set {
                side: Side::Buy,
                price: Price::new(px),
                qty: Qty::new(1),
            })
            .unwrap();
        }
        b.apply_update(BookUpdate::Delete {
            side: Side::Buy,
            price: Price::new(300),
        })
        .unwrap();
        assert_eq!(b.best_bid().unwrap().0, Price::new(200));
    }
}
