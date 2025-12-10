#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_sign_loss)]

//! # `replay-engine` — deterministic event-sourced replay.
//!
//! Per ADR-0002, every state change is first written to an append-only
//! event log; in-memory state is rebuilt by replaying events. This crate
//! provides:
//!
//! - [`event::DomainEvent`] — unified event type covering market data,
//!   orders, risk, positions, and control plane
//! - [`log::EventLog`] / [`log::FileEventLog`] — append-only persistence
//! - [`driver::ReplayDriver`] — drives risk/match/book to rebuild state
//! - [`driver::ReplayMode`] — real-time / accelerated / step / deterministic
//! - [`backtest::BacktestReport`] — PnL / fill quality / latency summary
//!
//! ## Invariants
//!
//! 1. **append-only** — events, once written, are never modified.
//! 2. **deterministic** — `replay(events, init_state)` is a pure function.
//! 3. **monotonic seq** — event ids strictly increasing.

/// Unified `DomainEvent`.
pub mod event;
/// `EventLog` trait and file-backed implementation.
pub mod log;
/// Replay driver.
pub mod driver;
/// Backtest report.
pub mod backtest;
/// Error types.
pub mod error;

pub use backtest::BacktestReport;
pub use driver::{ReplayDriver, ReplayMode};
pub use error::ReplayError;
pub use event::{DomainEvent, EventEnvelope};
pub use log::{EventLog, FileEventLog, MemoryEventLog};
