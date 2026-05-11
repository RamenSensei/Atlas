// =============================================================================
// crates/amm-sim/src/error.rs
// =============================================================================

use thiserror::Error;

/// AMM simulator errors.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AmmError {
    /// Reserve is too small to satisfy the swap.
    #[error("insufficient liquidity: need {needed}, have {available}")]
    InsufficientLiquidity {
        /// Amount required.
        needed: i128,
        /// Amount available.
        available: i128,
    },

    /// Invalid input parameter (negative or zero amount, etc.).
    #[error("invalid amount: {reason}")]
    InvalidAmount {
        /// Reason for the failure.
        reason: String,
    },

    /// Arithmetic overflow beyond `i128` range.
    #[error("arithmetic overflow: {context}")]
    Overflow {
        /// Context in which the overflow occurred.
        context: &'static str,
    },

    /// Tick range is malformed (V3 specific).
    #[error("invalid tick range: lower={lower} >= upper={upper}")]
    InvalidTickRange {
        /// Lower bound.
        lower: i32,
        /// Upper bound.
        upper: i32,
    },

    /// Caller does not hold enough LP shares.
    #[error("insufficient LP shares: need {needed}, have {available}")]
    InsufficientLpShares {
        /// Shares required.
        needed: i128,
        /// Shares held.
        available: i128,
    },

    /// Slippage exceeded the caller's tolerance.
    #[error("slippage exceeded: min_out={min_out}, actual={actual}")]
    SlippageExceeded {
        /// User-supplied minimum output.
        min_out: i128,
        /// Actual output.
        actual: i128,
    },
}
