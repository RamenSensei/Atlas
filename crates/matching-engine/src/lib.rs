//! # `matching-engine` — Price-Time Priority matching
//!
//! Single-symbol matching engine producing fills, execution reports, and book
//! updates from incoming orders.
//!
//! ## Invariants
//!
//! 1. Quantity conservation: `taker_filled + remaining + sum(maker_filled)`
//!    equals the original taker quantity.
//! 2. The book is never crossed after a `place_order` call returns.
//! 3. Price priority: a taker buy consumes the lowest ask first.
//! 4. Time priority: within a price level, orders are matched FIFO.
//!
//! ## Key types
//!
//! - [`Order`] — incoming order (simplified FIX `NewOrderSingle`)
//! - [`Fill`] — a single trade
//! - [`ExecutionReport`] — simplified FIX `ExecutionReport`
//! - [`MatchingEngine`] — matching state machine

#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::too_many_arguments)]
#![allow(clippy::too_many_lines)]

/// `MatchingEngine` implementation.
pub mod engine;
/// Error type.
pub mod error;
/// `Fill` and `ExecutionReport`.
pub mod event;
/// `Order` and `OrderState`.
pub mod order;

pub use engine::MatchingEngine;
pub use error::MatchingError;
pub use event::{ExecutionReport, Fill};
pub use order::{Order, OrderState};
