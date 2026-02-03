// =============================================================================
// crates/observability/src/lib.rs — observability entry point
// -----------------------------------------------------------------------------
// Centralizes Prometheus metrics and tracing initialization shared by every
// binary in the workspace. Each binary on startup runs:
//
//   1. observability::init_tracing(...)
//   2. observability::serve_metrics(addr).await
//
// and then increments the predefined metrics from `metrics`.
// =============================================================================

#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![allow(clippy::missing_errors_doc)]

//! # `observability` — unified Prometheus metrics and tracing
//!
//! Example:
//!
//! ```ignore
//! use observability::{init_tracing, serve_metrics, metrics};
//!
//! init_tracing("info")?;
//! tokio::spawn(serve_metrics("127.0.0.1:9092".parse()?));
//!
//! metrics::ORDERS_PLACED_TOTAL.with_label_values(&["BTC-USD", "buy"]).inc();
//! ```

/// Global registry and the axum router that exposes it.
pub mod exporter;
/// Predefined metric set.
pub mod metrics;
/// Tracing subscriber setup.
pub mod logging;
/// Error types.
pub mod error;

pub use error::ObservabilityError;
pub use exporter::{metrics_router, serve_metrics};
pub use logging::init_tracing;
