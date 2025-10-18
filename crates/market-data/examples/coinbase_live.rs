//! Live Coinbase demo: subscribes to BTC-USD level2, rebuilds a `BTreeBook`,
//! and prints best bid/ask every 2 seconds for 60 seconds.
//!
//! ```sh
//! cargo run --release --example coinbase_live --package market-data
//! ```

use std::time::Duration;

use book_core::{BTreeBook, OrderBook};
use market_data::{
    coinbase::CoinbaseConfig, CoinbaseSource, MarketDataSource, MarketEventKind,
};
use tokio::time::{interval, Instant};
use tracing::{info, warn};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    info!("Atlas-MARS Coinbase live demo starting");

    let cfg = CoinbaseConfig {
        product_ids: vec!["BTC-USD".to_string()],
        channel: "level2_batch".to_string(),
        subscribe_heartbeat: true,
        ..Default::default()
    };
    let mut src = CoinbaseSource::connect(cfg).await?;

    let mut book = BTreeBook::new();

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut report_tick = interval(Duration::from_secs(2));
    report_tick.tick().await; // Drop the immediate-fire tick.

    let mut events_received: u64 = 0;
    let mut errors: u64 = 0;

    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => {
                info!(events_received, errors, "60s reached, exiting");
                break;
            }
            _ = report_tick.tick() => {
                let bid = book.best_bid();
                let ask = book.best_ask();
                info!(
                    events_received,
                    errors,
                    bid_levels = book.bid_level_count(),
                    ask_levels = book.ask_level_count(),
                    ?bid,
                    ?ask,
                    "status"
                );
            }
            ev = src.next_event() => {
                match ev {
                    None => {
                        warn!("source ended");
                        break;
                    }
                    Some(Err(e)) => {
                        errors += 1;
                        warn!(error = %e, "event error");
                    }
                    Some(Ok(event)) => {
                        events_received += 1;
                        if let MarketEventKind::Book(update) = event.kind {
                            if let Err(e) = book.apply_update(update) {
                                warn!(error = %e, "book apply error");
                            }
                        }
                    }
                }
            }
        }
    }

    info!("done");
    Ok(())
}
