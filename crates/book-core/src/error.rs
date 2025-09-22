//! Errors produced by `book-core` order book backends.

use thiserror::Error;

use core_types::{Price, Side};

/// Error type for order book operations.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum BookError {
    /// `best_bid >= best_ask` was observed. Indicates a logic error or
    /// disordered market data feed.
    #[error("crossed book detected: best_bid={best_bid:?} >= best_ask={best_ask:?}")]
    Crossed {
        /// Current best bid.
        best_bid: Price,
        /// Current best ask.
        best_ask: Price,
    },

    /// Price falls outside the allowed range. Only relevant to the
    /// Vec-by-tick backend.
    #[error("price {price:?} out of range [{min:?}, {max:?}]")]
    PriceOutOfRange {
        /// Offending price.
        price: Price,
        /// Lower bound of the allowed range.
        min: Price,
        /// Upper bound of the allowed range.
        max: Price,
    },

    /// Attempted to delete a level that does not exist.
    #[error("level not found: side={side:?}, price={price:?}")]
    LevelNotFound {
        /// Side of the missing level.
        side: Side,
        /// Price of the missing level.
        price: Price,
    },
}
