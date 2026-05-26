//! Vec-by-tick order book.
//!
//! Stores each side as a contiguous `Vec<Qty>` indexed by
//! `(price - min_price) / tick`, with a parallel `u64` bitset marking the
//! non-empty buckets. `best_bid` is then a single `leading_zeros` scan, and
//! `apply_update` is constant time. Suitable for narrow price ranges with
//! aligned tick grids; not appropriate when the price range is wide or
//! sparsely populated.

use core_types::{Price, Qty, Side};

use crate::book::{BookSnapshot, OrderBook};
use crate::error::BookError;
use crate::level::Level;
use crate::update::BookUpdate;

/// One side (bid or ask) of an [`ArrayTickBook`].
#[derive(Debug)]
struct SideBook {
    /// Price corresponding to index 0.
    min_price: Price,
    /// Tick size in raw units.
    tick: i64,
    /// Total bucket count.
    capacity: usize,
    /// Quantity per bucket.
    qty: Vec<Qty>,
    /// Bitset marking non-empty buckets, 64 buckets per `u64`.
    bitset: Vec<u64>,
    /// Cached count of non-empty buckets for `O(1)` level counts.
    nonzero_count: usize,
}

impl SideBook {
    fn new(min_price: Price, tick: i64, capacity: usize) -> Self {
        let bitset_len = capacity.div_ceil(64);
        Self {
            min_price,
            tick,
            capacity,
            qty: vec![Qty::zero(); capacity],
            bitset: vec![0u64; bitset_len],
            nonzero_count: 0,
        }
    }

    /// Maps a `Price` to its bucket index, or `None` if the price falls
    /// outside the range or off the tick grid.
    #[inline]
    fn index_of(&self, price: Price) -> Option<usize> {
        let diff = price.raw().checked_sub(self.min_price.raw())?;
        if diff < 0 {
            return None;
        }
        if diff % self.tick != 0 {
            return None;
        }
        let idx = (diff / self.tick) as usize;
        if idx >= self.capacity {
            return None;
        }
        Some(idx)
    }

    /// Maps a bucket index back to its `Price`.
    #[inline]
    fn price_at(&self, idx: usize) -> Price {
        Price::new(self.min_price.raw() + (idx as i64) * self.tick)
    }

    #[inline]
    fn bit_set(&mut self, idx: usize) {
        self.bitset[idx / 64] |= 1u64 << (idx % 64);
    }

    #[inline]
    fn bit_clear(&mut self, idx: usize) {
        self.bitset[idx / 64] &= !(1u64 << (idx % 64));
    }

    /// Writes `q` into bucket `idx`. A zero `q` clears the bucket.
    fn set(&mut self, idx: usize, q: Qty) {
        let was_nonzero = !self.qty[idx].is_zero();
        let is_nonzero = !q.is_zero();
        self.qty[idx] = q;
        match (was_nonzero, is_nonzero) {
            (false, true) => {
                self.bit_set(idx);
                self.nonzero_count += 1;
            }
            (true, false) => {
                self.bit_clear(idx);
                self.nonzero_count -= 1;
            }
            _ => {}
        }
    }

    /// Returns the highest non-empty bucket index, used for `best_bid`.
    fn highest_nonzero_index(&self) -> Option<usize> {
        for (i, word) in self.bitset.iter().enumerate().rev() {
            if *word != 0 {
                let bit_in_word = 63 - word.leading_zeros() as usize;
                return Some(i * 64 + bit_in_word);
            }
        }
        None
    }

    /// Returns the lowest non-empty bucket index, used for `best_ask`.
    fn lowest_nonzero_index(&self) -> Option<usize> {
        for (i, word) in self.bitset.iter().enumerate() {
            if *word != 0 {
                let bit_in_word = word.trailing_zeros() as usize;
                return Some(i * 64 + bit_in_word);
            }
        }
        None
    }

    fn iter_nonzero_desc(&self) -> impl Iterator<Item = (Price, Qty)> + '_ {
        (0..self.capacity)
            .rev()
            .filter(move |i| !self.qty[*i].is_zero())
            .map(move |i| (self.price_at(i), self.qty[i]))
    }

    fn iter_nonzero_asc(&self) -> impl Iterator<Item = (Price, Qty)> + '_ {
        (0..self.capacity)
            .filter(move |i| !self.qty[*i].is_zero())
            .map(move |i| (self.price_at(i), self.qty[i]))
    }

    fn clear(&mut self) {
        self.qty.iter_mut().for_each(|q| *q = Qty::zero());
        self.bitset.iter_mut().for_each(|w| *w = 0);
        self.nonzero_count = 0;
    }
}

/// Vec-by-tick order book.
///
/// Allocates both sides on construction from `(min_price, max_price, tick)`.
pub struct ArrayTickBook {
    bids: SideBook,
    asks: SideBook,
}

impl ArrayTickBook {
    /// Constructs an empty book over the given price range and tick.
    ///
    /// # Panics
    ///
    /// Panics if `tick <= 0` or `max_price <= min_price`.
    #[must_use]
    pub fn new(min_price: Price, max_price: Price, tick: Price) -> Self {
        assert!(tick.raw() > 0, "tick must be > 0");
        assert!(max_price.raw() > min_price.raw(), "max > min required");
        let range = max_price.raw() - min_price.raw();
        let capacity = (range / tick.raw() + 1) as usize;
        Self {
            bids: SideBook::new(min_price, tick.raw(), capacity),
            asks: SideBook::new(min_price, tick.raw(), capacity),
        }
    }

    /// Demonstration constructor: `[$1, $100k]` at $0.01 tick (scale-8 raw
    /// units). Allocates roughly 80 MB per side; for production use a
    /// rolling-window subset.
    #[must_use]
    pub fn crypto_default() -> Self {
        Self::new(
            Price::new(100_000_000),
            Price::new(10_000_000_000_000),
            Price::new(1_000_000),
        )
    }

    /// Lightweight default: `[$0, $1000]` at $0.01 tick (~800 KB per side).
    #[must_use]
    pub fn light_default() -> Self {
        Self::new(
            Price::zero(),
            Price::new(100_000_000_000),
            Price::new(1_000_000),
        )
    }

    fn side_mut(&mut self, side: Side) -> &mut SideBook {
        match side {
            Side::Buy => &mut self.bids,
            Side::Sell => &mut self.asks,
        }
    }
}

impl OrderBook for ArrayTickBook {
    fn best_bid(&self) -> Option<(Price, Qty)> {
        let idx = self.bids.highest_nonzero_index()?;
        Some((self.bids.price_at(idx), self.bids.qty[idx]))
    }

    fn best_ask(&self) -> Option<(Price, Qty)> {
        let idx = self.asks.lowest_nonzero_index()?;
        Some((self.asks.price_at(idx), self.asks.qty[idx]))
    }

    fn apply_update(&mut self, update: BookUpdate) -> Result<(), BookError> {
        match update {
            BookUpdate::Set { side, price, qty } => {
                let s = self.side_mut(side);
                let idx = s.index_of(price).ok_or(BookError::PriceOutOfRange {
                    price,
                    min: s.min_price,
                    max: Price::new(s.min_price.raw() + (s.capacity as i64 - 1) * s.tick),
                })?;
                s.set(idx, qty);
            }
            BookUpdate::Delete { side, price } => {
                let s = self.side_mut(side);
                if let Some(idx) = s.index_of(price) {
                    s.set(idx, Qty::zero());
                }
            }
            BookUpdate::Add { side, price, qty } => {
                let s = self.side_mut(side);
                let idx = s.index_of(price).ok_or(BookError::PriceOutOfRange {
                    price,
                    min: s.min_price,
                    max: Price::new(s.min_price.raw() + (s.capacity as i64 - 1) * s.tick),
                })?;
                let new_qty = s.qty[idx] + qty;
                s.set(idx, new_qty);
            }
            BookUpdate::Reduce { side, price, qty } => {
                let s = self.side_mut(side);
                if let Some(idx) = s.index_of(price) {
                    let cur = s.qty[idx];
                    if cur > qty {
                        s.set(idx, cur - qty);
                    } else {
                        s.set(idx, Qty::zero());
                    }
                }
            }
            BookUpdate::Trade { .. } => {}
            BookUpdate::Clear => {
                self.bids.clear();
                self.asks.clear();
            }
            BookUpdate::Snapshot { bids, asks } => {
                self.bids.clear();
                self.asks.clear();
                for (p, q) in bids {
                    self.apply_update(BookUpdate::Set {
                        side: Side::Buy,
                        price: p,
                        qty: q,
                    })?;
                }
                for (p, q) in asks {
                    self.apply_update(BookUpdate::Set {
                        side: Side::Sell,
                        price: p,
                        qty: q,
                    })?;
                }
            }
        }
        Ok(())
    }

    fn snapshot(&self, depth: usize) -> BookSnapshot {
        let bids = self
            .bids
            .iter_nonzero_desc()
            .take(depth)
            .map(|(p, q)| Level::new(p, q))
            .collect();
        let asks = self
            .asks
            .iter_nonzero_asc()
            .take(depth)
            .map(|(p, q)| Level::new(p, q))
            .collect();
        BookSnapshot { bids, asks }
    }

    fn bid_level_count(&self) -> usize {
        self.bids.nonzero_count
    }

    fn ask_level_count(&self) -> usize {
        self.asks.nonzero_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    fn make_book() -> ArrayTickBook {
        ArrayTickBook::new(Price::zero(), Price::new(10_000), Price::new(1))
    }

    fn p(n: i64) -> Price {
        Price::new(n)
    }
    fn q(n: i64) -> Qty {
        Qty::new(n)
    }

    #[test]
    fn empty() {
        let b = make_book();
        assert_eq!(b.best_bid(), None);
        assert_eq!(b.best_ask(), None);
    }

    #[test]
    fn set_and_query() {
        let mut b = make_book();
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
    }

    #[test]
    fn out_of_range_errors() {
        let mut b = make_book();
        let r = b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(99_999_999),
            qty: q(1),
        });
        assert!(matches!(r, Err(BookError::PriceOutOfRange { .. })));
    }

    #[test]
    fn highest_nonzero_via_bitset() {
        let mut b = make_book();
        for px in [50, 100, 150] {
            b.apply_update(BookUpdate::Set {
                side: Side::Buy,
                price: p(px),
                qty: q(1),
            })
            .unwrap();
        }
        assert_eq!(b.best_bid().unwrap().0, p(150));
    }

    #[test]
    fn delete_updates_best() {
        let mut b = make_book();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(150),
            qty: q(1),
        })
        .unwrap();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: p(100),
            qty: q(1),
        })
        .unwrap();
        b.apply_update(BookUpdate::Delete {
            side: Side::Buy,
            price: p(150),
        })
        .unwrap();
        assert_eq!(b.best_bid(), Some((p(100), q(1))));
    }

    #[test]
    fn snapshot_correct_order() {
        let mut b = make_book();
        for px in [100, 200, 150] {
            b.apply_update(BookUpdate::Set {
                side: Side::Buy,
                price: p(px),
                qty: q(1),
            })
            .unwrap();
        }
        let s = b.snapshot(3);
        assert_eq!(s.bids[0].price.raw(), 200);
        assert_eq!(s.bids[1].price.raw(), 150);
        assert_eq!(s.bids[2].price.raw(), 100);
    }
}
