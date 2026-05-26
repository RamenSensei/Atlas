//! Risk-decision state: positions, open-order counts, market snapshots, and
//! the kill-switch flag. Grouping these in a single `RiskContext` keeps the
//! `RiskRule` interface stable and makes the state trivially serializable for
//! replay and audit.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use core_types::{Price, Qty, Side, Symbol};

/// Net position for a single symbol.
///
/// `net_qty` may be negative (short). Atlas-MARS uses a signed `i64`
/// representation throughout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    /// Net position quantity (positive=long, negative=short).
    pub net_qty: Qty,
    /// Weighted-average entry cost (for unrealized PnL).
    pub avg_cost: Price,
    /// Realized PnL (raw, scale=8).
    pub realized_pnl: i128,
}

impl Position {
    /// Unrealized PnL at the given mark price.
    ///
    /// `unrealized_pnl = net_qty × (mark_price - avg_cost)`
    ///
    /// Returns raw `i128` to avoid overflow; conversion to `Decimal` is the
    /// caller's responsibility.
    #[must_use]
    pub fn unrealized_pnl(&self, mark: Price) -> i128 {
        i128::from(self.net_qty.raw()) * (i128::from(mark.raw()) - i128::from(self.avg_cost.raw()))
    }

    /// Notional exposure (`|net_qty| × mark_price`), used by max-exposure checks.
    #[must_use]
    pub fn exposure(&self, mark: Price) -> i128 {
        i128::from(self.net_qty.abs().raw()) * i128::from(mark.raw())
    }
}

/// Per-symbol market snapshot used by risk rules.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MarketSnapshot {
    /// Best bid.
    pub best_bid: Option<Price>,
    /// Best ask.
    pub best_ask: Option<Price>,
    /// Mark price (mid or external oracle).
    pub mark_price: Option<Price>,
}

impl MarketSnapshot {
    /// Midpoint of best bid/ask.
    #[must_use]
    pub fn mid(&self) -> Option<Price> {
        match (self.best_bid, self.best_ask) {
            (Some(b), Some(a)) => Some(Price::new((b.raw() + a.raw()) / 2)),
            _ => None,
        }
    }
}

/// Full context required by risk rules.
#[derive(Debug, Clone, Default)]
pub struct RiskContext {
    /// Positions, keyed by symbol.
    pub positions: HashMap<Symbol, Position>,
    /// Live (resting) order count per symbol.
    pub open_orders: HashMap<Symbol, u32>,
    /// Market snapshot per symbol.
    pub markets: HashMap<Symbol, MarketSnapshot>,
    /// Daily realized PnL (raw, scale=8).
    pub daily_pnl_raw: i128,
    /// Kill-switch flag.
    pub kill_switch_on: bool,
}

impl RiskContext {
    /// Create an empty context.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Position for a symbol; returns the default `Position` if absent.
    #[must_use]
    pub fn position(&self, symbol: &Symbol) -> Position {
        self.positions.get(symbol).copied().unwrap_or_default()
    }

    /// Resting-order count for a symbol.
    #[must_use]
    pub fn open_count(&self, symbol: &Symbol) -> u32 {
        self.open_orders.get(symbol).copied().unwrap_or(0)
    }

    /// Market snapshot for a symbol; returns the default empty snapshot if absent.
    #[must_use]
    pub fn market(&self, symbol: &Symbol) -> MarketSnapshot {
        self.markets.get(symbol).cloned().unwrap_or_default()
    }

    /// Update position after a fill (post-trade tracking).
    ///
    /// Uses the weighted-average-cost method: adding to the same side updates
    /// `avg_cost`; reducing or flipping recognizes realized PnL on the
    /// consumed portion.
    pub fn apply_fill(&mut self, symbol: Symbol, side: Side, fill_price: Price, fill_qty: Qty) {
        let pos = self.positions.entry(symbol).or_default();
        let signed_qty = match side {
            Side::Buy => fill_qty.raw(),
            Side::Sell => -fill_qty.raw(),
        };

        let new_net = pos.net_qty.raw() + signed_qty;

        let prev_qty = pos.net_qty.raw();
        let same_direction = (prev_qty.signum() == signed_qty.signum()) || prev_qty == 0;

        if same_direction {
            // weighted avg: ((|prev|*avg) + (|sig|*px)) / (|prev|+|sig|)
            let prev_abs = prev_qty.abs();
            let add_abs = signed_qty.abs();
            let total_abs = prev_abs + add_abs;
            if total_abs > 0 {
                let new_avg = (i128::from(prev_abs) * i128::from(pos.avg_cost.raw())
                    + i128::from(add_abs) * i128::from(fill_price.raw()))
                    / i128::from(total_abs);
                pos.avg_cost = Price::new(i128_to_i64_saturating(new_avg));
            }
        } else {
            // Opposite direction: realize PnL on the consumed portion.
            let consumed = signed_qty.abs().min(prev_qty.abs());
            let pnl_per_unit = i128::from(fill_price.raw()) - i128::from(pos.avg_cost.raw());
            let signed_pnl = i128::from(consumed) * pnl_per_unit * i128::from(prev_qty.signum());
            pos.realized_pnl += signed_pnl;
            self.daily_pnl_raw += signed_pnl;

            // If the position flipped sign, the remainder uses fill_price as new basis.
            let remainder = signed_qty.abs() - consumed;
            if remainder > 0 {
                pos.avg_cost = fill_price;
            }
        }

        pos.net_qty = Qty::new(new_net);
    }
}

fn i128_to_i64_saturating(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value.is_negative() {
        i64::MIN
    } else {
        i64::MAX
    })
}
