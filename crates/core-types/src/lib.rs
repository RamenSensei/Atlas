//! # `core-types` — Atlas-MARS shared domain primitives
//!
//! This crate provides the foundational value types used across the rest of
//! Atlas-MARS:
//!
//! - [`Price`] — fixed-point price (`i64` raw units, scale carried out-of-band)
//! - [`Qty`] — fixed-point quantity
//! - [`Symbol`] — inline trading-pair identifier (up to 16 bytes)
//! - [`OrderId`] — globally unique 64-bit order id
//! - [`Timestamp`] — nanosecond wall-clock timestamp
//! - [`Side`], [`OrderType`], [`TimeInForce`] — order enumerations
//!
//! All types use the newtype pattern over fixed-width integers so that the
//! type system distinguishes price, quantity, and id at no runtime cost.
//! Fixed-point representation is used in place of `f64` to avoid the
//! precision loss inherent in binary floating point (see
//! `docs/adr/0003-fixed-point-price.md`).

#![warn(missing_docs)]
#![warn(unsafe_op_in_unsafe_fn)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::missing_errors_doc)]

/// Side, order type, time-in-force, and related enums.
pub mod enums;
/// Crate-wide error type.
pub mod error;
/// Order identifiers.
pub mod ids;
/// Fixed-point price type.
pub mod price;
/// Fixed-point quantity type.
pub mod qty;
/// Compile-time `Scale` configuration.
pub mod scale;
/// Trading-pair identifier.
pub mod symbol;
/// Timestamps and monotonic clock.
pub mod time;

pub use enums::{ExecType, OrderType, RejectReason, Side, TimeInForce};
pub use error::CoreError;
pub use ids::{ClientOrderId, OrderId, OrderIdGenerator};
pub use price::Price;
pub use qty::Qty;
pub use scale::{Scale, ScaleConfig, DEFAULT_PRICE_SCALE, DEFAULT_QTY_SCALE};
pub use symbol::Symbol;
pub use time::{Monotonic, Nanos, Timestamp};

#[cfg(test)]
mod sanity {
    use super::*;

    #[test]
    fn types_are_reachable_from_crate_root() {
        assert_eq!(Price::zero().raw(), 0);
        assert_eq!(Qty::zero().raw(), 0);
        assert_eq!(Side::Buy.as_char(), 'B');
        assert!(matches!(OrderType::Limit, OrderType::Limit));
        assert_eq!(TimeInForce::Gtc, TimeInForce::default());
    }
}
