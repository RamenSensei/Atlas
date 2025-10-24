//! Errors produced by the matching engine.

use thiserror::Error;

use core_types::{OrderId, RejectReason};

/// Matching engine error type.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum MatchingError {
    /// Order rejected by pre-trade validation.
    #[error("order rejected: {reason:?}")]
    Rejected {
        /// Reject reason.
        reason: RejectReason,
    },

    /// Cancel or replace referenced an unknown order id.
    #[error("order not found: {0}")]
    OrderNotFound(OrderId),

    /// Idempotency violation: duplicate `client_order_id`.
    #[error("duplicate client_order_id")]
    DuplicateClOrdId,

    /// Internal invariant violation (should not occur).
    #[error("internal: {0}")]
    Internal(&'static str),
}
