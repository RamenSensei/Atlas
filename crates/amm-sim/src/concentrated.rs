// =============================================================================
// crates/amm-sim/src/concentrated.rs — simplified Uniswap V3 pool
// -----------------------------------------------------------------------------
// V2 spreads LP liquidity across the entire `(0, inf)` price range, but in
// practice nearly all volume trades within a tight band around the mid; most
// of the deposited capital is idle.
//
// V3 lets each LP pick a price range `[p_a, p_b]`:
// - liquidity is only active inside the range,
// - if price crosses `p_b` the position is entirely in token X,
// - if price crosses `p_a` it is entirely in token Y,
// - same notional capital can service ~4000x the volume.
//
// V3 discretizes price via `tick = log_{1.0001}(price)`. Each tick is a 1bps
// step. Providing `L` units of liquidity over `[tick_lower, tick_upper]` is
// equivalent to a V2 pool with virtual reserves
//
//     x_virt = L * (sqrt(p_upper) - sqrt(p)) / (sqrt(p) * sqrt(p_upper))
//     y_virt = L * (sqrt(p) - sqrt(p_lower))
//
// While price stays in range, a swap behaves like V2 with reserves
// `(x_virt + x_real, y_virt + y_real)`.
//
// Simplifications in this implementation:
// - a single LP position spanning the whole pool,
// - `sqrt(price)` is stored as `f64` (real V3 uses Q64.96 fixed point),
// - cross-tick liquidity is not modelled (crossing the range returns
//   `LiquidityExhausted`).
//
// Suitable for studying V3 mechanics; not suitable for production use.
// =============================================================================

use serde::{Deserialize, Serialize};

use crate::error::AmmError;

// =============================================================================
// Tick types
// =============================================================================

/// A V3 tick. `price = 1.0001^tick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Tick(pub i32);

impl Tick {
    /// Returns `sqrt(price)` at this tick.
    #[must_use]
    pub fn sqrt_price(self) -> f64 {
        // sqrt(1.0001^tick) = 1.0001^(tick/2)
        (1.0001_f64).powf(self.0 as f64 / 2.0)
    }

    /// Returns `price` at this tick.
    #[must_use]
    pub fn price(self) -> f64 {
        (1.0001_f64).powf(self.0 as f64)
    }
}

/// Tick range `[lower, upper]` defining an LP position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TickRange {
    /// Lower bound.
    pub lower: Tick,
    /// Upper bound (must be greater than `lower`).
    pub upper: Tick,
}

impl TickRange {
    /// Constructs a tick range.
    pub fn new(lower: i32, upper: i32) -> Result<Self, AmmError> {
        if lower >= upper {
            return Err(AmmError::InvalidTickRange { lower, upper });
        }
        Ok(Self {
            lower: Tick(lower),
            upper: Tick(upper),
        })
    }

    /// Returns whether `price` falls inside the range.
    #[must_use]
    pub fn contains_price(&self, price: f64) -> bool {
        self.lower.price() <= price && price < self.upper.price()
    }
}

// =============================================================================
// ConcentratedLiquidityPool — simplified V3 pool with a single LP position
// =============================================================================

/// Simplified V3-style pool.
///
/// **Simplification**: the whole pool corresponds to one LP position. Real V3
/// has many positions; active liquidity changes as the current price moves
/// between ticks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConcentratedLiquidityPool {
    /// LP tick range.
    pub range: TickRange,
    /// Current `sqrt(price)`.
    pub sqrt_price: f64,
    /// Liquidity `L` (geometric mean of the virtual reserves).
    pub liquidity: f64,
    /// Fee in basis points.
    pub fee_bps: i64,
}

impl ConcentratedLiquidityPool {
    /// Creates a pool seeded with `liquidity` over `range`.
    ///
    /// `initial_sqrt_price` must lie inside `range` (out-of-range positions are
    /// entirely in one token, which this simplified pool does not model).
    pub fn create(
        range: TickRange,
        initial_sqrt_price: f64,
        liquidity: f64,
        fee_bps: i64,
    ) -> Result<Self, AmmError> {
        if liquidity <= 0.0 || initial_sqrt_price <= 0.0 {
            return Err(AmmError::InvalidAmount {
                reason: "liquidity / sqrt_price must be positive".into(),
            });
        }
        let p_l = range.lower.sqrt_price();
        let p_u = range.upper.sqrt_price();
        if initial_sqrt_price < p_l || initial_sqrt_price > p_u {
            return Err(AmmError::InvalidAmount {
                reason: format!(
                    "initial sqrt_price {initial_sqrt_price} out of range [{p_l}, {p_u}]"
                ),
            });
        }
        Ok(Self {
            range,
            sqrt_price: initial_sqrt_price,
            liquidity,
            fee_bps,
        })
    }

    /// Current price.
    #[must_use]
    pub fn price(&self) -> f64 {
        self.sqrt_price * self.sqrt_price
    }

    /// Virtual reserve of token X.
    #[must_use]
    pub fn virtual_x(&self) -> f64 {
        let p_u = self.range.upper.sqrt_price();
        // L * (sqrt(p_upper) - sqrt(p)) / (sqrt(p) * sqrt(p_upper))
        self.liquidity * (p_u - self.sqrt_price) / (self.sqrt_price * p_u)
    }

    /// Virtual reserve of token Y.
    #[must_use]
    pub fn virtual_y(&self) -> f64 {
        let p_l = self.range.lower.sqrt_price();
        self.liquidity * (self.sqrt_price - p_l)
    }

    // -------------------------------------------------------------------------
    // Swap: dx units of X -> Y
    // -------------------------------------------------------------------------

    /// Swaps `amount_in` of token X for token Y.
    ///
    /// Math:
    /// - `L * (1/sqrt(p) - 1/sqrt(p_old)) = dx` (after fee)
    /// - so `1/sqrt(p_new) = 1/sqrt(p_old) + dx_eff / L`
    /// - `dy = L * (sqrt(p_old) - sqrt(p_new))`
    pub fn swap_x_to_y(&mut self, amount_in: f64) -> Result<f64, AmmError> {
        if amount_in <= 0.0 {
            return Err(AmmError::InvalidAmount {
                reason: "amount_in must be > 0".into(),
            });
        }
        let dx_eff = amount_in * (1.0 - self.fee_bps as f64 / 10_000.0);
        let inv_p_old = 1.0 / self.sqrt_price;
        let inv_p_new = inv_p_old + dx_eff / self.liquidity;
        let new_sqrt_p = 1.0 / inv_p_new;
        let p_l = self.range.lower.sqrt_price();
        if new_sqrt_p < p_l {
            return Err(AmmError::InsufficientLiquidity {
                needed: (self.virtual_y() * 2.0) as i128,
                available: self.virtual_y() as i128,
            });
        }
        let dy = self.liquidity * (self.sqrt_price - new_sqrt_p);
        self.sqrt_price = new_sqrt_p;
        Ok(dy)
    }

    /// Symmetric swap: `amount_in` of token Y for token X.
    pub fn swap_y_to_x(&mut self, amount_in: f64) -> Result<f64, AmmError> {
        if amount_in <= 0.0 {
            return Err(AmmError::InvalidAmount {
                reason: "amount_in must be > 0".into(),
            });
        }
        let dy_eff = amount_in * (1.0 - self.fee_bps as f64 / 10_000.0);
        let new_sqrt_p = self.sqrt_price + dy_eff / self.liquidity;
        let p_u = self.range.upper.sqrt_price();
        if new_sqrt_p > p_u {
            return Err(AmmError::InsufficientLiquidity {
                needed: (self.virtual_x() * 2.0) as i128,
                available: self.virtual_x() as i128,
            });
        }
        let dx = self.liquidity * (1.0 / self.sqrt_price - 1.0 / new_sqrt_p);
        self.sqrt_price = new_sqrt_p;
        Ok(dx)
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_to_price_sanity() {
        // tick = 0 -> price = 1
        assert!((Tick(0).price() - 1.0).abs() < 1e-9);
        // tick = 23028 -> price ≈ 10 (since ln(10)/ln(1.0001) ≈ 23030)
        let p = Tick(23028).price();
        assert!((p - 10.0).abs() < 0.01);
    }

    #[test]
    fn pool_creation_valid_range() {
        let r = TickRange::new(-100, 100).unwrap();
        let p = ConcentratedLiquidityPool::create(r, 1.0, 1_000_000.0, 30).unwrap();
        assert_eq!(p.price(), 1.0);
        assert!(p.virtual_x() > 0.0);
        assert!(p.virtual_y() > 0.0);
    }

    #[test]
    fn invalid_range_rejected() {
        assert!(TickRange::new(100, 50).is_err());
        assert!(TickRange::new(50, 50).is_err());
    }

    #[test]
    fn swap_x_to_y_decreases_price() {
        let r = TickRange::new(-1000, 1000).unwrap();
        let mut p = ConcentratedLiquidityPool::create(r, 1.0, 1_000_000.0, 30).unwrap();
        let price_before = p.price();
        let dy = p.swap_x_to_y(1000.0).unwrap();
        assert!(dy > 0.0);
        assert!(p.price() < price_before);
    }

    #[test]
    fn swap_y_to_x_increases_price() {
        let r = TickRange::new(-1000, 1000).unwrap();
        let mut p = ConcentratedLiquidityPool::create(r, 1.0, 1_000_000.0, 30).unwrap();
        let price_before = p.price();
        let dx = p.swap_y_to_x(1000.0).unwrap();
        assert!(dx > 0.0);
        assert!(p.price() > price_before);
    }

    #[test]
    fn concentrated_swap_consistency_within_range() {
        // For equal `L` and price, small in-range swaps depend only on `L`
        // and current price, not on the range bounds.
        let narrow = TickRange::new(-50, 50).unwrap();
        let wide = TickRange::new(-5000, 5000).unwrap();
        let mut p_narrow = ConcentratedLiquidityPool::create(narrow, 1.0, 100_000.0, 0).unwrap();
        let mut p_wide = ConcentratedLiquidityPool::create(wide, 1.0, 100_000.0, 0).unwrap();
        // Small `dx`: stays inside `narrow`.
        let dy_narrow = p_narrow.swap_x_to_y(10.0).unwrap();
        let dy_wide = p_wide.swap_x_to_y(10.0).unwrap();
        assert!(
            (dy_narrow - dy_wide).abs() < 1e-6,
            "dy_narrow={dy_narrow} dy_wide={dy_wide}"
        );
    }

    #[test]
    fn concentrated_capital_efficiency_via_virtual_reserves() {
        // Capital efficiency in V3: for the same `L`, a narrower range
        // requires smaller `virtual_y` (less actual capital).
        let narrow = TickRange::new(-100, 100).unwrap();
        let wide = TickRange::new(-10000, 10000).unwrap();
        let p_n = ConcentratedLiquidityPool::create(narrow, 1.0, 1000.0, 0).unwrap();
        let p_w = ConcentratedLiquidityPool::create(wide, 1.0, 1000.0, 0).unwrap();
        assert!(p_n.virtual_y() < p_w.virtual_y());
        assert!(p_n.virtual_x() < p_w.virtual_x());
    }

    #[test]
    fn swap_runs_out_of_range() {
        // Narrow range + large swap pushes price past the lower tick.
        let r = TickRange::new(-10, 10).unwrap();
        let mut p = ConcentratedLiquidityPool::create(r, 1.0, 100.0, 30).unwrap();
        let r = p.swap_x_to_y(10_000.0);
        assert!(matches!(r, Err(AmmError::InsufficientLiquidity { .. })));
    }
}
