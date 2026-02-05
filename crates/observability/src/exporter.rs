// =============================================================================
// crates/observability/src/exporter.rs — HTTP /metrics exposition
// -----------------------------------------------------------------------------
// Provides two entry points:
//   - `metrics_router()`: an `axum::Router` that can be mounted into any app
//   - `serve_metrics(addr)`: a standalone HTTP server bound to `addr`
//
// `/metrics` returns the Prometheus text exposition format.
// =============================================================================

use std::net::SocketAddr;

use axum::{response::IntoResponse, routing::get, Router};
use prometheus::{Encoder, TextEncoder};
use tracing::{info, warn};

use crate::error::ObservabilityError;
use crate::metrics::REGISTRY;

// =============================================================================
// metrics_router
// =============================================================================

/// Builds an `axum` router exposing `/metrics` and `/healthz`.
#[must_use]
pub fn metrics_router() -> Router {
    Router::new()
        .route("/metrics", get(metrics_handler))
        .route("/healthz", get(|| async { "ok" }))
}

/// `/metrics` handler: encodes the registry in Prometheus text format.
async fn metrics_handler() -> impl IntoResponse {
    let encoder = TextEncoder::new();
    let metric_families = REGISTRY.gather();
    let mut buf = Vec::with_capacity(8192);
    if let Err(e) = encoder.encode(&metric_families, &mut buf) {
        warn!(error = %e, "metrics encode failed");
        return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, String::new());
    }
    let body = match String::from_utf8(buf) {
        Ok(s) => s,
        Err(e) => {
            warn!(error = %e, "metrics utf8 conversion failed");
            return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, String::new());
        }
    };
    (axum::http::StatusCode::OK, body)
}

// =============================================================================
// serve_metrics
// =============================================================================

/// Runs a `/metrics` HTTP server on `addr` until the future is dropped.
pub async fn serve_metrics(addr: SocketAddr) -> Result<(), ObservabilityError> {
    crate::metrics::force_lazy_init();
    crate::metrics::record_process_start();

    let app = metrics_router();
    let listener = tokio::net::TcpListener::bind(addr).await?;
    info!(%addr, "metrics HTTP server listening");
    axum::serve(listener, app)
        .await
        .map_err(ObservabilityError::Io)?;
    Ok(())
}

// =============================================================================
// Tests
// =============================================================================
