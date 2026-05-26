// =============================================================================
// services/order-gateway/src/main.rs — Rust gRPC server entry point
// -----------------------------------------------------------------------------
// Startup order:
//   1. Parse CLI: --addr / --metrics-addr / --symbol / --pg-url / --ch-url
//   2. Initialise tracing
//   3. Spawn the `/metrics` HTTP server
//   4. Optionally connect Postgres / ClickHouse and spawn background writers
//   5. Build `EngineState`
//   6. Serve gRPC via `tonic`
//   7. Graceful shutdown on Ctrl-C
// =============================================================================

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use tonic::transport::Server;
use tracing::{info, warn};

use atlas_pb::v1::control_plane_server::ControlPlaneServer;
use core_types::Symbol;

mod market_feed;
mod service;
mod state;

use market_feed::{spawn_market_data, MarketDataRuntimeConfig};
use service::ControlPlaneSvc;
use state::EngineState;

#[derive(Parser, Debug)]
#[command(version, about = "Atlas-MARS Rust gRPC order gateway")]
struct Cli {
    /// gRPC listen address.
    #[arg(long, default_value = "[::1]:50051")]
    addr: String,
    /// Prometheus `/metrics` listen address.
    #[arg(long, default_value = "127.0.0.1:9092")]
    metrics_addr: String,
    /// Symbol served in single-symbol mode.
    #[arg(long, default_value = "BTC-USD")]
    symbol: String,
    /// Enable Postgres audit persistence.
    #[arg(long)]
    pg_url: Option<String>,
    /// Enable ClickHouse fill time-series persistence.
    #[arg(long)]
    ch_url: Option<String>,
    /// Market-data source: off, synthetic, or coinbase.
    #[arg(long, default_value = "synthetic")]
    market_data_source: String,
    /// Coinbase WebSocket URL used when --market-data-source=coinbase.
    #[arg(long, default_value = "wss://ws-feed.exchange.coinbase.com")]
    market_data_url: String,
    /// Coinbase channel used when --market-data-source=coinbase.
    #[arg(long, default_value = "level2_batch")]
    market_data_channel: String,
    /// Delay between synthetic feed events.
    #[arg(long, default_value_t = 250)]
    market_data_interval_ms: u64,
    /// PRNG seed for deterministic synthetic feed data.
    #[arg(long, default_value_t = 42)]
    market_data_seed: u64,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    observability::init_tracing("info").map_err(|e| anyhow::anyhow!(e.to_string()))?;

    let addr: SocketAddr = cli.addr.parse()?;
    let metrics_addr: SocketAddr = cli.metrics_addr.parse()?;
    let symbol = Symbol::new(&cli.symbol)?;
    info!(%addr, %metrics_addr, %symbol, "starting Atlas-MARS order-gateway");

    // 1. Spawn the metrics endpoint.
    tokio::spawn(async move {
        if let Err(e) = observability::serve_metrics(metrics_addr).await {
            warn!(error = %e, "metrics server error");
        }
    });

    // 2. Optional persistence writers.
    let audit_writer = if let Some(url) = &cli.pg_url {
        match persistence::PostgresAuditStore::connect(persistence::PostgresConfig {
            url: url.clone(),
            max_connections: 8,
        })
        .await
        {
            Ok(store) => {
                info!(url = %url, "Postgres audit enabled");
                Some(persistence::spawn_audit_writer(Arc::new(store)))
            }
            Err(e) => {
                warn!(error = %e, "Postgres connect failed; audit disabled");
                None
            }
        }
    } else {
        None
    };

    let fill_writer = if let Some(url) = &cli.ch_url {
        let cfg = persistence::ClickHouseConfig {
            url: url.clone(),
            ..Default::default()
        };
        match persistence::ClickHouseFillStore::new(cfg).await {
            Ok(store) => {
                info!(url = %url, "ClickHouse fill TS enabled");
                Some(persistence::spawn_fill_writer(Arc::new(store)))
            }
            Err(e) => {
                warn!(error = %e, "ClickHouse connect failed; fills TS disabled");
                None
            }
        }
    } else {
        None
    };

    // 3. Engine state.
    let state = EngineState::with_persistence(symbol, audit_writer, fill_writer);
    let _market_data_task = spawn_market_data(
        state.clone(),
        MarketDataRuntimeConfig {
            source: cli.market_data_source.clone(),
            url: cli.market_data_url.clone(),
            channel: cli.market_data_channel.clone(),
            synthetic_interval: Duration::from_millis(cli.market_data_interval_ms),
            synthetic_seed: cli.market_data_seed,
        },
    );
    let svc = ControlPlaneSvc::new(state);

    // 4. gRPC server with graceful shutdown.
    Server::builder()
        .add_service(ControlPlaneServer::new(svc))
        .serve_with_shutdown(addr, async {
            let _ = tokio::signal::ctrl_c().await;
            info!("ctrl-c received, shutting down");
        })
        .await?;

    info!("order-gateway exited cleanly");
    Ok(())
}
