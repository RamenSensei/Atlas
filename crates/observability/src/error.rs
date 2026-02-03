// =============================================================================
// crates/observability/src/error.rs
// =============================================================================

use thiserror::Error;

/// Errors produced by the `observability` crate.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ObservabilityError {
    /// Metric registration failed (typically a duplicate name).
    #[error("prometheus: {0}")]
    Prometheus(#[from] prometheus::Error),

    /// HTTP listener failed.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    /// Tracing initialization failed.
    #[error("tracing: {0}")]
    Tracing(String),
}
