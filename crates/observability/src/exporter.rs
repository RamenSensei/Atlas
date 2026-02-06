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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{ORDERS_PLACED_TOTAL, ORDER_LATENCY_SECONDS};

    #[tokio::test]
    async fn metrics_endpoint_returns_prom_format() {
        // Touch a couple of metrics.
        ORDERS_PLACED_TOTAL
            .with_label_values(&["TEST-USD", "buy"])
            .inc_by(3);
        ORDER_LATENCY_SECONDS
            .with_label_values(&["TEST-USD"])
            .observe(0.000_5);

        // Spin up an ephemeral server.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = metrics_router();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // Give the server a moment to bind.
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let body = reqwest::get(format!("http://{addr}/metrics"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();

        // Metric names should appear.
        assert!(
            body.contains("atlas_orders_placed_total"),
            "missing metric in body:\n{body}"
        );
        assert!(body.contains("atlas_order_latency_seconds"));
        // Histogram bucket row.
        assert!(body.contains("le=\"0.0005\"") || body.contains("le=\"0.001\""));

        handle.abort();
    }
}
