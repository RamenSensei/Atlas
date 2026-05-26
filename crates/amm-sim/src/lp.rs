// =============================================================================
// crates/amm-sim/src/lp.rs — LP positions and impermanent loss
// -----------------------------------------------------------------------------
// An LP automatically holds a pair `(x, y)`. As price moves:
//   - price up   -> the AMM sells X (the LP receives less of the appreciated token)
//   - price down -> the AMM buys X (the LP increases exposure to the falling token)
//
// Compared with simply holding `(x, y)`, the LP underperforms by the
// impermanent-loss factor.
//
// For V2 CPMM, let `r = p / p_0`. Then
//
//   IL(r) = 2 * sqrt(r) / (1 + r) - 1
//
//   r = 1.0  -> IL = 0
//   r = 2.0  -> IL ~ -5.7%
//   r = 4.0  -> IL ~ -20%
//   r = 0.5  -> IL ~ -5.7%   (symmetric)
//
// Note: IL is measured before fee revenue. When fees exceed IL the LP is
// still profitable.
// =============================================================================

use serde::{Deserialize, Serialize};

use crate::cpmm::ConstantProductPool;

// =============================================================================
// LpPosition
// =============================================================================

/// LP position record used to compute IL and accrued fees.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LpPosition {
    /// LP shares held.
    pub shares: i128,
    /// Mid price at entry (Q64).
    pub entry_price_q64: u64,
    /// X deposited at entry.
    pub initial_x: i128,
    /// Y deposited at entry.
    pub initial_y: i128,
}

impl LpPosition {
    /// Constructs a position (call after `pool.add_liquidity`).
    pub fn new(shares: i128, entry_price_q64: u64, initial_x: i128, initial_y: i128) -> Self {
        Self {
            shares,
            entry_price_q64,
            initial_x,
            initial_y,
        }
    }

    /// Current `(x, y)` if the position were withdrawn now.
    pub fn current_holdings(&self, pool: &ConstantProductPool) -> (i128, i128) {
        if pool.total_shares == 0 {
            return (0, 0);
        }
        let dx = (pool.reserve_x * self.shares) / pool.total_shares;
        let dy = (pool.reserve_y * self.shares) / pool.total_shares;
        (dx, dy)
    }

    /// Current value denominated in Y: `x * price + y`.
    pub fn current_value_y(&self, pool: &ConstantProductPool) -> f64 {
        let (x, y) = self.current_holdings(pool);
        let p = (pool.reserve_y as f64) / (pool.reserve_x as f64).max(1.0);
        x as f64 * p + y as f64
    }

    /// Value of the "just hold" baseline (no LP participation).
    pub fn hold_value_y(&self, pool: &ConstantProductPool) -> f64 {
        let p = (pool.reserve_y as f64) / (pool.reserve_x as f64).max(1.0);
        self.initial_x as f64 * p + self.initial_y as f64
    }

    /// Current IL as a fraction relative to just-hold (negative means loss).
    pub fn impermanent_loss_pct(&self, pool: &ConstantProductPool) -> f64 {
        let lp_v = self.current_value_y(pool);
        let hodl_v = self.hold_value_y(pool);
        if hodl_v <= 0.0 {
            return 0.0;
        }
        (lp_v - hodl_v) / hodl_v
    }
}

// =============================================================================
// Closed-form IL (pure function; useful for tests and teaching)
// =============================================================================

/// Returns the theoretical IL for a given price ratio `r = p_now / p_entry`.
///
/// `IL(r) = 2 * sqrt(r) / (1 + r) - 1`
///
/// Handy for cross-checking the pool-driven calculation.
#[must_use]
pub fn impermanent_loss_pct(price_ratio: f64) -> f64 {
    if price_ratio <= 0.0 {
        return 0.0;
    }
    2.0 * price_ratio.sqrt() / (1.0 + price_ratio) - 1.0
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_zero_when_price_unchanged() {
        assert!((impermanent_loss_pct(1.0)).abs() < 1e-9);
    }

    #[test]
    fn il_symmetric_under_reciprocal() {
        // IL(2.0) == IL(0.5)
        let il_up = impermanent_loss_pct(2.0);
        let il_down = impermanent_loss_pct(0.5);
        assert!((il_up - il_down).abs() < 1e-9);
    }

    #[test]
    fn il_2x_price_approx_minus_5_7_pct() {
        let il = impermanent_loss_pct(2.0);
        // Literature: r=2 -> IL ~ -5.72%
        assert!((il + 0.0572).abs() < 0.001);
    }

    #[test]
    fn il_4x_price_approx_minus_20_pct() {
        let il = impermanent_loss_pct(4.0);
        // Literature: r=4 -> IL ~ -20%
        assert!((il + 0.20).abs() < 0.001);
    }

    #[test]
    fn lp_position_in_pool_no_price_change_no_loss() {
        let (pool, shares) = ConstantProductPool::create(1_000, 4_000, 0).unwrap();
        let entry_price = pool.mid_price_q64();
        let pos = LpPosition::new(shares, entry_price, 1_000, 4_000);
        // No swap, no IL.
        let il = pos.impermanent_loss_pct(&pool);
        assert!(il.abs() < 0.01);
    }

    #[test]
    fn lp_position_after_swap_has_il() {
        // Zero-fee pool to isolate IL.
        let (mut pool, shares) = ConstantProductPool::create(1_000_000, 4_000_000, 0).unwrap();
        let entry_price = pool.mid_price_q64();
        let pos = LpPosition::new(shares, entry_price, 1_000_000, 4_000_000);
        // Push 100k X to move price meaningfully.
        let _ = pool.swap_x_to_y(100_000, 0).unwrap();
        let il = pos.impermanent_loss_pct(&pool);
        assert!(il < 0.0);
        // But not catastrophic.
        assert!(il > -0.5);
    }
}
