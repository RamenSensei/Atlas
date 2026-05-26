//! Backtest summary report produced by a replay run: event counts, fills,
//! VWAP, realized PnL, and the final book checksum (used for equivalence
//! checks).

use serde::{Deserialize, Serialize};

use core_types::{Price, Qty};
use matching_engine::Fill;

use crate::driver::{ReplayDriver, ReplayStats};

/// Summary report for one replay/backtest run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestReport {
    /// Wall-clock time at report generation (ISO-8601).
    pub generated_at: String,
    /// Number of events processed.
    pub events_processed: usize,
    /// Number of risk rejections.
    pub rejects: usize,
    /// Number of fills.
    pub fills: usize,
    /// Total filled quantity (taker side, raw qty sum).
    pub total_filled_qty_raw: i128,
    /// Total notional (raw price × raw qty, scale=16).
    pub total_notional_raw: i128,
    /// Volume-weighted average price (raw, scale=8); 0 if no fills.
    pub vwap_raw: i64,
    /// Total realized PnL (scale=8).
    pub realized_pnl_raw: i128,
    /// Final book checksum (used for equivalence assertions).
    pub final_book_checksum: u64,
}

impl BacktestReport {
    /// Build a report from a driver and the fills it produced.
    #[must_use]
    pub fn from_driver(driver: &ReplayDriver, fills: &[Fill]) -> Self {
        let stats: ReplayStats = driver.stats();

        let mut total_qty: i128 = 0;
        let mut total_notional: i128 = 0;
        for f in fills {
            let q = i128::from(f.qty.raw());
            let p = i128::from(f.price.raw());
            total_qty += q;
            total_notional += p * q;
        }

        let vwap = if total_qty == 0 {
            0
        } else {
            // total_notional / total_qty is already scale=8.
            i128_to_i64_saturating(total_notional / total_qty)
        };

        let realized_pnl: i128 = driver.ctx.positions.values().map(|p| p.realized_pnl).sum();

        Self {
            generated_at: chrono::Utc::now().to_rfc3339(),
            events_processed: stats.processed,
            rejects: stats.rejected,
            fills: stats.fills,
            total_filled_qty_raw: total_qty,
            total_notional_raw: total_notional,
            vwap_raw: vwap,
            realized_pnl_raw: realized_pnl,
            final_book_checksum: stats.final_book_checksum,
        }
    }

    /// VWAP as a `Price`.
    #[must_use]
    pub fn vwap(&self) -> Price {
        Price::new(self.vwap_raw)
    }

    /// Total filled qty as `Qty`, or `None` if it overflows `i64`.
    #[must_use]
    pub fn total_filled_qty(&self) -> Option<Qty> {
        i64::try_from(self.total_filled_qty_raw).ok().map(Qty::new)
    }

    /// Render a human-readable summary.
    #[must_use]
    pub fn render(&self) -> String {
        format!(
            "Backtest Report\n\
             ────────────────────────\n\
             Generated:     {}\n\
             Events:        {}\n\
             Rejects:       {}\n\
             Fills:         {}\n\
             Total Qty:     {}\n\
             VWAP (raw):    {}\n\
             Realized PnL:  {}\n\
             Book checksum: 0x{:016x}\n",
            self.generated_at,
            self.events_processed,
            self.rejects,
            self.fills,
            self.total_filled_qty_raw,
            self.vwap_raw,
            self.realized_pnl_raw,
            self.final_book_checksum,
        )
    }
}

fn i128_to_i64_saturating(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value.is_negative() {
        i64::MIN
    } else {
        i64::MAX
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_types::Symbol;
    use risk_engine::RiskEngine;

    use crate::driver::{ReplayDriver, ReplayMode};

    #[test]
    fn empty_report() {
        let driver = ReplayDriver::new(
            Symbol::new("BTC-USD").unwrap(),
            RiskEngine::new(),
            ReplayMode::Deterministic,
        );
        let r = BacktestReport::from_driver(&driver, &[]);
        assert_eq!(r.events_processed, 0);
        assert_eq!(r.fills, 0);
        assert_eq!(r.vwap_raw, 0);
    }
}
