//! Market-data ingestion for the order gateway.
//!
//! The matching engine remains the local simulator of order entry. This task
//! keeps the public book snapshot tied to a real or deterministic feed so the
//! UI and HTTP APIs are driven by market data instead of an empty placeholder.

use std::sync::Arc;
use std::time::Duration;

use book_core::BookUpdate;
use core_types::{Price, Qty, Timestamp};
use market_data::coinbase::{CoinbaseConfig, COINBASE_WS_URL};
use market_data::event::{MarketEvent, MarketEventKind, VenueId};
use market_data::synthetic::SyntheticConfig;
use market_data::{CoinbaseSource, MarketDataSource, SyntheticSource};
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::state::EngineState;

/// Runtime configuration for market-data ingestion.
#[derive(Debug, Clone)]
pub struct MarketDataRuntimeConfig {
    /// Source name: `off`, `synthetic`, or `coinbase`.
    pub source: String,
    /// WebSocket URL used by the Coinbase source.
    pub url: String,
    /// Coinbase channel, usually `level2_batch`.
    pub channel: String,
    /// Delay between synthetic events. Ignored by live sources.
    pub synthetic_interval: Duration,
    /// PRNG seed for deterministic synthetic data.
    pub synthetic_seed: u64,
}

impl Default for MarketDataRuntimeConfig {
    fn default() -> Self {
        Self {
            source: "synthetic".to_string(),
            url: COINBASE_WS_URL.to_string(),
            channel: "level2_batch".to_string(),
            synthetic_interval: Duration::from_millis(250),
            synthetic_seed: 42,
        }
    }
}

/// Starts the configured market-data task.
pub fn spawn_market_data(
    state: Arc<EngineState>,
    cfg: MarketDataRuntimeConfig,
) -> Option<JoinHandle<()>> {
    match cfg.source.trim().to_ascii_lowercase().as_str() {
        "off" | "none" | "disabled" => {
            set_market_data_connected(&state, "off", VenueId::Unknown, false);
            info!("market-data ingestion disabled");
            None
        }
        "synthetic" => Some(tokio::spawn(run_synthetic(state, cfg))),
        "coinbase" => Some(tokio::spawn(run_coinbase(state, cfg))),
        other => {
            warn!(source = %other, "unknown market-data source; ingestion disabled");
            set_market_data_connected(&state, other, VenueId::Unknown, false);
            None
        }
    }
}

async fn run_synthetic(state: Arc<EngineState>, cfg: MarketDataRuntimeConfig) {
    let source = "synthetic";
    set_market_data_connected(&state, source, VenueId::Synthetic, true);
    seed_synthetic_book(&state, source);

    let mut src = SyntheticSource::new(
        SyntheticConfig {
            total_events: None,
            seed: cfg.synthetic_seed,
            ..Default::default()
        },
        state.symbol,
    );

    info!(
        symbol = %state.symbol,
        interval_ms = cfg.synthetic_interval.as_millis(),
        "synthetic market-data source started"
    );

    while let Some(next) = src.next_event().await {
        match next {
            Ok(event) => apply_market_event(&state, source, event),
            Err(err) => warn!(error = %err, "synthetic market-data error"),
        }
        tokio::time::sleep(cfg.synthetic_interval).await;
    }

    set_market_data_connected(&state, source, VenueId::Synthetic, false);
}

async fn run_coinbase(state: Arc<EngineState>, cfg: MarketDataRuntimeConfig) {
    let source = "coinbase";
    let venue = VenueId::Coinbase;
    let mut backoff = Duration::from_secs(1);

    loop {
        set_market_data_connected(&state, source, venue, false);
        let coinbase_cfg = CoinbaseConfig {
            product_ids: vec![state.symbol.as_str().to_string()],
            channel: cfg.channel.clone(),
            subscribe_heartbeat: true,
            url: cfg.url.clone(),
        };

        match CoinbaseSource::connect(coinbase_cfg).await {
            Ok(mut src) => {
                info!(symbol = %state.symbol, url = %cfg.url, channel = %cfg.channel, "coinbase market-data source connected");
                set_market_data_connected(&state, source, venue, true);
                backoff = Duration::from_secs(1);

                while let Some(next) = src.next_event().await {
                    match next {
                        Ok(event) => apply_market_event(&state, source, event),
                        Err(err) => {
                            warn!(error = %err, "coinbase market-data stream error");
                            set_market_data_connected(&state, source, venue, false);
                            break;
                        }
                    }
                }
            }
            Err(err) => {
                warn!(error = %err, backoff = ?backoff, "coinbase market-data connect failed");
            }
        }

        tokio::time::sleep(backoff).await;
        backoff = std::cmp::min(backoff * 2, Duration::from_secs(30));
    }
}

fn seed_synthetic_book(state: &EngineState, source: &str) {
    let mid = Price::new(5_000_000_000_000);
    let tick = Price::new(1_000_000);
    let mut bids = Vec::with_capacity(20);
    let mut asks = Vec::with_capacity(20);

    for level in 1..=20 {
        let offset = level as i64 * tick.raw();
        let qty = Qty::new(100_000_000 + level as i64 * 5_000_000);
        bids.push((Price::new(mid.raw() - offset), qty));
        asks.push((Price::new(mid.raw() + offset), qty));
    }

    let now = Timestamp::now();
    apply_market_event(
        state,
        source,
        MarketEvent {
            symbol: state.symbol,
            seq: 0,
            venue_ts: now,
            local_ts: now,
            venue: VenueId::Synthetic,
            kind: MarketEventKind::Book(BookUpdate::Snapshot { bids, asks }),
        },
    );
}

fn apply_market_event(state: &EngineState, source: &str, event: MarketEvent) {
    if event.symbol != state.symbol {
        return;
    }

    let symbol = state.symbol.as_str().to_string();
    let venue = event.venue.to_string();
    observability::metrics::MARKET_DATA_SOURCE_INFO
        .with_label_values(&[&symbol, source, &venue])
        .set(1);
    observability::metrics::MARKET_DATA_LAST_SEQUENCE
        .with_label_values(&[&symbol, source, &venue])
        .set(clamp_u64_to_i64(event.seq));

    match event.kind {
        MarketEventKind::Book(update) => {
            observability::metrics::MARKET_DATA_EVENTS_TOTAL
                .with_label_values(&[&symbol, source, &venue, "book"])
                .inc();
            if update.modifies_book() {
                state.apply_book_update(update);
                state.publish_book_snapshot();
            }
        }
        MarketEventKind::Trade { .. } => {
            observability::metrics::MARKET_DATA_EVENTS_TOTAL
                .with_label_values(&[&symbol, source, &venue, "trade"])
                .inc();
        }
        MarketEventKind::Heartbeat => {
            observability::metrics::MARKET_DATA_EVENTS_TOTAL
                .with_label_values(&[&symbol, source, &venue, "heartbeat"])
                .inc();
        }
    }
}

fn set_market_data_connected(state: &EngineState, source: &str, venue: VenueId, connected: bool) {
    let symbol = state.symbol.as_str().to_string();
    let venue = venue.to_string();
    observability::metrics::MARKET_DATA_SOURCE_INFO
        .with_label_values(&[&symbol, source, &venue])
        .set(1);
    observability::metrics::MARKET_DATA_UP
        .with_label_values(&[&symbol, source, &venue])
        .set(if connected { 1 } else { 0 });
}

fn clamp_u64_to_i64(value: u64) -> i64 {
    std::cmp::min(value, i64::MAX as u64) as i64
}
