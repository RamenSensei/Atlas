//! Order book update events.
//!
//! All state changes to an [`crate::OrderBook`] go through these events.
//! Variants follow `Set` / `Delete` semantics (Coinbase l2update style) and
//! `Add` / `Reduce` semantics (ITCH-style incremental updates).

use serde::{Deserialize, Serialize};

use core_types::{Price, Qty, Side};

/// A single order book update.
///
/// All variants except `Snapshot` are idempotent under repeated application.
///
/// # Coinbase mapping
///
/// A Coinbase WS `l2update` message of the form
///
/// ```json
/// {"type":"l2update", "changes":[["buy","50000.00","1.0"], ...]}
/// ```
///
/// translates as `qty > 0` -> [`BookUpdate::Set`] and `qty == 0` ->
/// [`BookUpdate::Delete`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BookUpdate {
    /// Replace the resting quantity at `price`. Inserts the level if it does
    /// not yet exist.
    Set {
        /// Side of the book.
        side: Side,
        /// Price.
        price: Price,
        /// New total quantity at this level (must be > 0).
        qty: Qty,
    },

    /// Remove the level at `price`.
    Delete {
        /// Side of the book.
        side: Side,
        /// Price.
        price: Price,
    },

    /// Add to the resting quantity at `price` (ITCH-style).
    Add {
        /// Side of the book.
        side: Side,
        /// Price.
        price: Price,
        /// Quantity to add.
        qty: Qty,
    },

    /// Decrement the resting quantity at `price`. The level is removed if
    /// the result is zero or negative.
    Reduce {
        /// Side of the book.
        side: Side,
        /// Price.
        price: Price,
        /// Quantity to subtract.
        qty: Qty,
    },

    /// Trade event. Does not modify book state; the corresponding `Reduce`
    /// is expected to accompany it on the relevant level.
    Trade {
        /// Taker side.
        taker_side: Side,
        /// Trade price.
        price: Price,
        /// Trade quantity.
        qty: Qty,
    },

    /// Clear the entire book.
    Clear,

    /// Full replacement snapshot. Bids should be in descending price order,
    /// asks in ascending.
    Snapshot {
        /// Bid levels.
        bids: Vec<(Price, Qty)>,
        /// Ask levels.
        asks: Vec<(Price, Qty)>,
    },
}

impl BookUpdate {
    /// Returns true if the update mutates book state.
    #[must_use]
    pub fn modifies_book(&self) -> bool {
        !matches!(self, Self::Trade { .. })
    }

    /// Returns the side associated with the update, if any.
    #[must_use]
    pub fn side(&self) -> Option<Side> {
        match self {
            Self::Set { side, .. }
            | Self::Delete { side, .. }
            | Self::Add { side, .. }
            | Self::Reduce { side, .. } => Some(*side),
            Self::Trade { taker_side, .. } => Some(*taker_side),
            Self::Clear | Self::Snapshot { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifies_book() {
        assert!(BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(10),
        }
        .modifies_book());

        assert!(!BookUpdate::Trade {
            taker_side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(1),
        }
        .modifies_book());
    }

    #[test]
    fn serde_roundtrip() {
        let u = BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(10),
        };
        let j = serde_json::to_string(&u).unwrap();
        let back: BookUpdate = serde_json::from_str(&j).unwrap();
        assert_eq!(u, back);
    }
}
