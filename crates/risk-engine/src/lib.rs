#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::doc_markdown)]

//! # `risk-engine` — pluggable pre/post-trade risk rule engine.
//!
//! Given an order plus the current position/account/market snapshot, the
//! engine returns an Approve / Reject / Warning decision. Rules are data
//! (each implements [`RiskRule`]); the engine evaluates them in severity
//! order and short-circuits on the first reject.
//!
//! ## Key types
//!
//! - [`RiskContext`] — positions, PnL, market snapshots, kill-switch flag
//! - [`RiskRule`] — single-rule trait
//! - [`RiskCheckResult`] — per-rule outcome (Approved / Rejected / Warning)
//! - [`RiskEngine`] — rule registry and evaluator
//!
//! ## Built-in rules
//!
//! - [`rules::MaxOrderQty`] — per-order quantity cap
//! - [`rules::MaxOrderNotional`] — per-order notional cap
//! - [`rules::MaxOpenOrders`] — open-order count cap per account
//! - [`rules::FatFingerBand`] — reject orders that deviate from mid beyond N bps
//! - [`rules::MaxPosition`] — net-position cap
//! - [`rules::DailyLossLimit`] — daily loss circuit breaker
//! - [`rules::KillSwitch`] — admin kill switch

/// Risk context (account state + market snapshots).
pub mod context;
/// Engine.
pub mod engine;
/// Error types.
pub mod error;
/// `RiskRule` trait and result types.
pub mod rule;
/// Built-in rule set.
pub mod rules;

pub use context::{Position, RiskContext};
pub use engine::{Decision, RiskEngine};
pub use error::RiskError;
pub use rule::{RiskCheckResult, RiskRule, RuleId, Severity};
