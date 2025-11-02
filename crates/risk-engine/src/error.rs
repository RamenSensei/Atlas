use thiserror::Error;

/// Configuration errors raised by the risk engine.
///
/// A rule rejecting an order is **not** an `Error`; it surfaces as
/// `RiskCheckResult::Rejected`.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum RiskError {
    /// Invalid rule configuration.
    #[error("invalid rule config: {0}")]
    InvalidConfig(String),

    /// Duplicate `RuleId` on registration.
    #[error("duplicate rule id: {0}")]
    DuplicateRuleId(String),
}
