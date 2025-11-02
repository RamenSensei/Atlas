//! `RiskRule` trait and result types.
//!
//! A rule has a stable [`RuleId`] (used for audit/metrics labels), a
//! [`Severity`] tier, and a pure `check` function over (`RiskContext`,
//! `Order`). Rules must be side-effect free so replay and concurrent
//! evaluation produce identical results.

use core_types::RejectReason;
use matching_engine::Order;

use crate::context::RiskContext;

/// Stable rule identifier (used in audit logs and metric labels).
pub type RuleId = &'static str;

/// Severity tier; controls evaluation order and whether a rejection is fatal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Must reject (KillSwitch, DailyLossLimit).
    Critical,
    /// Rejects when the check fails (MaxQty, FatFinger).
    Hard,
    /// Records a warning but does not block.
    Soft,
}

/// Result of evaluating a single rule.
///
/// `Warning` is neither OK nor Err, so we use a three-variant enum rather
/// than `Result<(), Rejected>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiskCheckResult {
    /// Rule passed.
    Approved,
    /// Rule rejected the order.
    Rejected {
        /// Rule that rejected.
        rule_id: RuleId,
        /// Standard reject reason (surfaced in ExecutionReport).
        reason: RejectReason,
        /// Human-readable detail.
        detail: String,
    },
    /// Rule emitted a warning; the order still proceeds.
    Warning {
        /// Rule that emitted the warning.
        rule_id: RuleId,
        /// Description.
        detail: String,
    },
}

impl RiskCheckResult {
    /// Whether this is a rejection.
    #[must_use]
    pub fn is_rejected(&self) -> bool {
        matches!(self, Self::Rejected { .. })
    }

    /// Whether the order is allowed to proceed (Approved or Warning).
    #[must_use]
    pub fn is_approved(&self) -> bool {
        !self.is_rejected()
    }
}

/// A pluggable risk rule.
///
/// Implementations of [`check`](RiskRule::check) must be **pure**: the same
/// inputs must always yield the same output. This is required for replay,
/// unit testing, and concurrent evaluation.
//
// Must remain dyn-compatible: no generic methods; return concrete types.
pub trait RiskRule: Send + Sync {
    /// Stable rule id (used for dedup, audit, and metrics).
    fn id(&self) -> RuleId;

    /// Severity tier.
    fn severity(&self) -> Severity;

    /// Evaluate the rule.
    fn check(&self, ctx: &RiskContext, order: &Order) -> RiskCheckResult;
}
