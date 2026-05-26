//! # `book-core` — order book primitives
//!
//! Provides the [`OrderBook`] trait and three reference implementations
//! ([`BTreeBook`], [`ArrayTickBook`], [`HashHeapBook`]) sharing the same
//! event-driven update model via [`BookUpdate`]. See
//! `docs/adr/0004-order-book-data-structure.md` for the design trade-offs.
//!
//! ## Quick start
//!
//! ```
//! use book_core::{OrderBook, BookUpdate, impls::BTreeBook};
//! use core_types::{Price, Qty, Side};
//!
//! let mut book = BTreeBook::new();
//! book.apply_update(BookUpdate::Add {
//!     side: Side::Buy,
//!     price: Price::new(100),
//!     qty: Qty::new(10),
//! });
//! assert_eq!(book.best_bid(), Some((Price::new(100), Qty::new(10))));
//! ```

#![warn(missing_docs)]
#![warn(unsafe_op_in_unsafe_fn)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_possible_wrap)]

/// `OrderBook` trait and snapshot type.
pub mod book;
/// Error type.
pub mod error;
/// Order book backends.
pub mod impls;
/// Level value type and helpers.
pub mod level;
/// Update events.
pub mod update;

pub use book::{BookSnapshot, OrderBook};
pub use error::BookError;
pub use impls::{ArrayTickBook, BTreeBook, HashHeapBook};
pub use level::Level;
pub use update::BookUpdate;

#[cfg(test)]
mod sanity {
    use super::*;
    use core_types::{Price, Qty, Side};

    #[test]
    fn trait_object_works() {
        let book: Box<dyn OrderBook> = Box::new(BTreeBook::new());
        assert_eq!(book.best_bid(), None);
    }

    #[test]
    fn smoke_basic_add() {
        let mut b = BTreeBook::new();
        b.apply_update(BookUpdate::Set {
            side: Side::Buy,
            price: Price::new(100),
            qty: Qty::new(10),
        })
        .unwrap();
        assert_eq!(b.best_bid(), Some((Price::new(100), Qty::new(10))));
    }
}
