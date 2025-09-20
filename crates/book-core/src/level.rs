//! Order book price level.

use serde::{Deserialize, Serialize};

use core_types::{Price, Qty};

/// A single price level: a price and the aggregated quantity resting there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Level {
    /// Price.
    pub price: Price,
    /// Total quantity at this price.
    pub qty: Qty,
}

impl Level {
    /// Constructs a level.
    #[must_use]
    #[inline]
    pub const fn new(price: Price, qty: Qty) -> Self {
        Self { price, qty }
    }

    /// Returns the raw notional `price * qty` as `i128` to avoid overflow.
    /// Callers are responsible for any scale normalization.
    #[must_use]
    #[inline]
    pub fn notional_raw(self) -> i128 {
        i128::from(self.price.raw()) * i128::from(self.qty.raw())
    }
}
