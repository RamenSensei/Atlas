//! Deterministic local synthetic market data source.
//!
//! Produces a controlled, reproducible [`MarketEvent`] stream using a seeded
//! ChaCha8 PRNG. Useful for CI tests, benchmarks, and replay seeds.

use async_trait::async_trait;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use book_core::BookUpdate;
use core_types::{Price, Qty, Side, Symbol, Timestamp};

use crate::error::MarketDataError;
use crate::event::{MarketEvent, MarketEventKind, VenueId};
use crate::source::MarketDataSource;

/// Configuration for [`SyntheticSource`].
#[derive(Debug, Clone)]
pub struct SyntheticConfig {
    /// Total number of events to emit (`None` = unbounded).
    pub total_events: Option<usize>,
    /// PRNG seed; identical seeds yield identical sequences.
    pub seed: u64,
    /// Starting mid price.
    pub mid_price: Price,
    /// Tick size in raw units.
    pub tick: Price,
    /// Price jitter expressed in ticks (`±price_jitter` around mid).
    pub price_jitter: i64,
    /// Minimum quantity.
    pub min_qty: Qty,
    /// Maximum quantity.
    pub max_qty: Qty,
}

impl Default for SyntheticConfig {
    fn default() -> Self {
        Self {
            total_events: Some(10_000),
            seed: 42,
            mid_price: Price::new(5_000_000_000_000), // $50_000 at scale 8
            tick: Price::new(1_000_000),              // $0.01 at scale 8
            price_jitter: 20,
            min_qty: Qty::new(10_000),
            max_qty: Qty::new(1_000_000),
        }
    }
}

/// Synthetic market data source.
///
/// Emits a mixture of `Set` (80%), `Reduce` (10%), `Delete` (5%), `Trade`
/// (3%), and `Heartbeat` (2%) events centered on `mid_price`.
pub struct SyntheticSource {
    cfg: SyntheticConfig,
    rng: ChaCha8Rng,
    symbol: Symbol,
    seq: u64,
    emitted: usize,
}

impl SyntheticSource {
    /// Constructs a source for the given symbol.
    pub fn new(cfg: SyntheticConfig, symbol: Symbol) -> Self {
        let rng = ChaCha8Rng::seed_from_u64(cfg.seed);
        Self {
            cfg,
            rng,
            symbol,
            seq: 0,
            emitted: 0,
        }
    }

    /// Default BTC-flavored configuration on a placeholder `SYN-BTC` symbol.
    ///
    /// # Panics
    ///
    /// Panics only if the hard-coded `SYN-BTC` symbol stops satisfying the
    /// symbol validator.
    pub fn default_btc() -> Self {
        let symbol = Symbol::new("SYN-BTC").expect("valid symbol");
        Self::new(SyntheticConfig::default(), symbol)
    }

    /// Generates one event (synchronous; no await).
    fn gen_one(&mut self) -> MarketEvent {
        let side = if self.rng.gen_bool(0.5) {
            Side::Buy
        } else {
            Side::Sell
        };
        let max_offset = self.cfg.price_jitter.max(1);
        let offset = self.rng.gen_range(1..=max_offset);
        let signed_offset = match side {
            Side::Buy => -offset,
            Side::Sell => offset,
        };
        let price = Price::new(self.cfg.mid_price.raw() + signed_offset * self.cfg.tick.raw());
        let qty = Qty::new(
            self.rng
                .gen_range(self.cfg.min_qty.raw()..=self.cfg.max_qty.raw()),
        );

        let r: f32 = self.rng.gen();
        let kind = if r < 0.80 {
            MarketEventKind::Book(BookUpdate::Set { side, price, qty })
        } else if r < 0.90 {
            MarketEventKind::Book(BookUpdate::Reduce { side, price, qty })
        } else if r < 0.95 {
            MarketEventKind::Book(BookUpdate::Delete { side, price })
        } else if r < 0.98 {
            MarketEventKind::Trade {
                taker_side: side,
                price,
                qty,
                trade_id: self.seq,
            }
        } else {
            MarketEventKind::Heartbeat
        };

        self.seq += 1;
        self.emitted += 1;
        let now = Timestamp::now();
        MarketEvent {
            symbol: self.symbol,
            seq: self.seq,
            venue_ts: now,
            local_ts: now,
            venue: VenueId::Synthetic,
            kind,
        }
    }
}

#[async_trait]
impl MarketDataSource for SyntheticSource {
    async fn next_event(&mut self) -> Option<Result<MarketEvent, MarketDataError>> {
        if let Some(total) = self.cfg.total_events {
            if self.emitted >= total {
                return None;
            }
        }
        Some(Ok(self.gen_one()))
    }

    fn venue(&self) -> VenueId {
        VenueId::Synthetic
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn produces_expected_count() {
        let cfg = SyntheticConfig {
            total_events: Some(100),
            seed: 1,
            ..Default::default()
        };
        let mut src = SyntheticSource::new(cfg, Symbol::new("SYN").unwrap());
        let mut n = 0;
        while let Some(Ok(_)) = src.next_event().await {
            n += 1;
        }
        assert_eq!(n, 100);
    }

    #[tokio::test]
    async fn seq_monotonic() {
        let cfg = SyntheticConfig {
            total_events: Some(50),
            seed: 1,
            ..Default::default()
        };
        let mut src = SyntheticSource::new(cfg, Symbol::new("SYN").unwrap());
        let mut last = 0;
        while let Some(Ok(ev)) = src.next_event().await {
            assert!(ev.seq > last);
            last = ev.seq;
        }
    }

    #[tokio::test]
    async fn deterministic_replay_same_seed() {
        let cfg1 = SyntheticConfig {
            total_events: Some(20),
            seed: 42,
            ..Default::default()
        };
        let cfg2 = cfg1.clone();
        let mut s1 = SyntheticSource::new(cfg1, Symbol::new("SYN").unwrap());
        let mut s2 = SyntheticSource::new(cfg2, Symbol::new("SYN").unwrap());
        for _ in 0..20 {
            let a = s1.next_event().await.unwrap().unwrap();
            let b = s2.next_event().await.unwrap().unwrap();
            // Timestamps come from `now()` and may differ; compare the rest.
            assert_eq!(a.seq, b.seq);
            assert_eq!(a.kind, b.kind);
        }
    }
}
