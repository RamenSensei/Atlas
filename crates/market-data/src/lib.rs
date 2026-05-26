//! # `market-data` — ingestion and normalization
//!
//! Normalizes feeds from heterogeneous venues (Coinbase, Binance, ITCH replay,
//! local synthetic) into a single [`MarketEvent`] stream consumed by
//! `book-core` and the matching engine.
//!
//! Provides:
//!
//! - [`MarketEvent`] — unified event type
//! - [`MarketDataSource`] — async trait implemented by every adapter
//! - [`coinbase::CoinbaseSource`] — production WebSocket client
//! - [`synthetic::SyntheticSource`] — deterministic local generator

#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]

/// Coinbase Exchange WebSocket adapter.
pub mod coinbase;
/// Error type.
pub mod error;
/// Unified `MarketEvent` types.
pub mod event;
/// `MarketDataSource` trait.
pub mod source;
/// Local synthetic source.
pub mod synthetic;

pub use coinbase::CoinbaseSource;
pub use error::MarketDataError;
pub use event::{MarketEvent, MarketEventKind, VenueId};
pub use source::MarketDataSource;
pub use synthetic::SyntheticSource;
