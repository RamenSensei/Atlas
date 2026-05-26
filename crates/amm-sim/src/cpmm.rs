// =============================================================================
// crates/amm-sim/src/cpmm.rs — Uniswap V2 constant-product AMM
// -----------------------------------------------------------------------------
// Math
//
// Reserves `(x, y)` obey the constant product invariant:
//     x * y = k
//
// Swap `dx` of token X for token Y, fee `f` (typically 0.003 = 30bps):
//     dx_eff = dx * (1 - f)
//     new_x  = x + dx_eff
//     new_y  = k / new_x = x * y / (x + dx_eff)
//     dy     = y - new_y = y * dx_eff / (x + dx_eff)
//
// Initial liquidity:
//     shares = sqrt(dx * dy)           (geometric mean; resists ratio griefing)
//     reserves = (x + dx, y + dy)
//
// Adding to an existing pool:
//     `(dx, dy)` must satisfy `dx/x = dy/y`
//     shares = dx/x * total_shares
//
// Removing liquidity:
//     returns `(x * shares/total_shares, y * shares/total_shares)`
//
// Precision
//   Real Uniswap V2 uses `uint112` for reserves and `uint256` intermediates.
//   We use `i128` (~3.4e38 range, more than enough for any realistic case).
//
// Fee design
//   V2 defaults to 30bps fully credited to LPs, with a separate protocol fee
//   (1/6 of the LP fee). The teaching version omits the protocol cut.
// =============================================================================

use serde::{Deserialize, Serialize};

use crate::error::AmmError;

// =============================================================================
// Pool
// =============================================================================

/// Uniswap V2-style constant-product pool.
///
/// Reserves are stored as raw `i128`; the unit interpretation is up to the
/// caller (we assume `scale=8`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConstantProductPool {
    /// Token X reserve.
    pub reserve_x: i128,
    /// Token Y reserve.
    pub reserve_y: i128,
    /// Total LP shares outstanding (initial `= sqrt(x * y)`).
    pub total_shares: i128,
    /// Fee in basis points (V2 default is 30 = 0.30%).
    pub fee_bps: i64,
}

/// Result of a single swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapResult {
    /// Input amount.
    pub amount_in: i128,
    /// Output amount.
    pub amount_out: i128,
    /// Fee paid (taken from the input side).
    pub fee_paid: i128,
    /// Price impact in bps relative to the pre-swap mid.
    pub price_impact_bps: i64,
    /// Mid price before the swap (Q64).
    pub mid_before_q64: u64,
    /// Mid price after the swap (Q64).
    pub mid_after_q64: u64,
}

impl ConstantProductPool {
    /// Creates a new pool with the supplied initial reserves.
    ///
    /// Returns `(pool, lp_shares_minted)`. Initial shares equal
    /// `sqrt(x * y)` (the Uniswap V2 geometric-mean formula).
    pub fn create(
        initial_x: i128,
        initial_y: i128,
        fee_bps: i64,
    ) -> Result<(Self, i128), AmmError> {
        if initial_x <= 0 || initial_y <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "initial reserves must be > 0".into(),
            });
        }
        // shares = sqrt(x * y); compute in u128 to avoid overflow.
        let product =
            (initial_x as u128)
                .checked_mul(initial_y as u128)
                .ok_or(AmmError::Overflow {
                    context: "create: x*y",
                })?;
        let shares = isqrt_u128(product) as i128;
        Ok((
            Self {
                reserve_x: initial_x,
                reserve_y: initial_y,
                total_shares: shares,
                fee_bps,
            },
            shares,
        ))
    }

    /// Returns `k = x * y`.
    #[must_use]
    pub fn k(&self) -> u128 {
        (self.reserve_x as u128) * (self.reserve_y as u128)
    }

    /// Mid price `y/x` in a simplified Q-format (`y << 32 / x`).
    #[must_use]
    pub fn mid_price_q64(&self) -> u64 {
        if self.reserve_x <= 0 {
            return 0;
        }
        let num = (self.reserve_y as u128) << 32;
        ((num / self.reserve_x as u128).min(u64::MAX as u128)) as u64
    }

    // -------------------------------------------------------------------------
    // Quote: compute amount_out without mutating reserves
    // -------------------------------------------------------------------------

    /// Returns the amount of Y received for swapping `amount_in` of X.
    ///
    /// Formula: `dy = y * dx_eff / (x + dx_eff)` where
    /// `dx_eff = dx * (10000 - fee_bps) / 10000`.
    pub fn quote_x_to_y(&self, amount_in: i128) -> Result<i128, AmmError> {
        if amount_in <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "amount_in must be > 0".into(),
            });
        }
        let fee_complement = (10_000 - self.fee_bps) as i128;
        let amount_in_eff = amount_in
            .checked_mul(fee_complement)
            .ok_or(AmmError::Overflow {
                context: "quote fee multiplication",
            })?
            / 10_000;
        let num = self
            .reserve_y
            .checked_mul(amount_in_eff)
            .ok_or(AmmError::Overflow {
                context: "quote numerator",
            })?;
        let denom = self
            .reserve_x
            .checked_add(amount_in_eff)
            .ok_or(AmmError::Overflow {
                context: "quote denominator",
            })?;
        if denom <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "denominator non-positive".into(),
            });
        }
        Ok(num / denom)
    }

    /// Symmetric Y -> X quote.
    pub fn quote_y_to_x(&self, amount_in: i128) -> Result<i128, AmmError> {
        if amount_in <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "amount_in must be > 0".into(),
            });
        }
        let fee_complement = (10_000 - self.fee_bps) as i128;
        let amount_in_eff = amount_in
            .checked_mul(fee_complement)
            .ok_or(AmmError::Overflow {
                context: "quote fee multiplication",
            })?
            / 10_000;
        let num = self
            .reserve_x
            .checked_mul(amount_in_eff)
            .ok_or(AmmError::Overflow {
                context: "quote numerator",
            })?;
        let denom = self
            .reserve_y
            .checked_add(amount_in_eff)
            .ok_or(AmmError::Overflow {
                context: "quote denominator",
            })?;
        if denom <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "denominator non-positive".into(),
            });
        }
        Ok(num / denom)
    }

    // -------------------------------------------------------------------------
    // Execute swap
    // -------------------------------------------------------------------------

    /// Swaps `amount_in` of X for Y, mutating reserves.
    pub fn swap_x_to_y(&mut self, amount_in: i128, min_out: i128) -> Result<SwapResult, AmmError> {
        let mid_before = self.mid_price_q64();
        let amount_out = self.quote_x_to_y(amount_in)?;
        if amount_out < min_out {
            return Err(AmmError::SlippageExceeded {
                min_out,
                actual: amount_out,
            });
        }
        if amount_out >= self.reserve_y {
            return Err(AmmError::InsufficientLiquidity {
                needed: amount_out,
                available: self.reserve_y,
            });
        }

        // Fee taken on the input side stays in the X reserve.
        let fee_paid = amount_in * (self.fee_bps as i128) / 10_000;

        self.reserve_x = self
            .reserve_x
            .checked_add(amount_in)
            .ok_or(AmmError::Overflow {
                context: "swap reserve_x",
            })?;
        self.reserve_y = self
            .reserve_y
            .checked_sub(amount_out)
            .ok_or(AmmError::Overflow {
                context: "swap reserve_y",
            })?;

        let mid_after = self.mid_price_q64();
        let price_impact_bps = calc_price_impact_bps(mid_before, mid_after);

        Ok(SwapResult {
            amount_in,
            amount_out,
            fee_paid,
            price_impact_bps,
            mid_before_q64: mid_before,
            mid_after_q64: mid_after,
        })
    }

    /// Symmetric Y -> X swap.
    pub fn swap_y_to_x(&mut self, amount_in: i128, min_out: i128) -> Result<SwapResult, AmmError> {
        let mid_before = self.mid_price_q64();
        let amount_out = self.quote_y_to_x(amount_in)?;
        if amount_out < min_out {
            return Err(AmmError::SlippageExceeded {
                min_out,
                actual: amount_out,
            });
        }
        if amount_out >= self.reserve_x {
            return Err(AmmError::InsufficientLiquidity {
                needed: amount_out,
                available: self.reserve_x,
            });
        }
        let fee_paid = amount_in * (self.fee_bps as i128) / 10_000;
        self.reserve_y = self
            .reserve_y
            .checked_add(amount_in)
            .ok_or(AmmError::Overflow {
                context: "swap reserve_y",
            })?;
        self.reserve_x = self
            .reserve_x
            .checked_sub(amount_out)
            .ok_or(AmmError::Overflow {
                context: "swap reserve_x",
            })?;
        let mid_after = self.mid_price_q64();
        let price_impact_bps = calc_price_impact_bps(mid_before, mid_after);
        Ok(SwapResult {
            amount_in,
            amount_out,
            fee_paid,
            price_impact_bps,
            mid_before_q64: mid_before,
            mid_after_q64: mid_after,
        })
    }

    // -------------------------------------------------------------------------
    // Liquidity provision
    // -------------------------------------------------------------------------

    /// Adds liquidity at the current pool ratio.
    ///
    /// V2 requires `dx/x = dy/y`, so callers commonly contribute slightly less
    /// of one token. Here we accept both deposits and mint shares equal to
    /// `min(dx/x, dy/y) * total_shares`.
    pub fn add_liquidity(&mut self, dx: i128, dy: i128) -> Result<i128, AmmError> {
        if dx <= 0 || dy <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "must provide both tokens".into(),
            });
        }
        // shares = min(dx/x, dy/y) * total
        let shares_x = (dx * self.total_shares) / self.reserve_x;
        let shares_y = (dy * self.total_shares) / self.reserve_y;
        let shares = shares_x.min(shares_y);
        if shares <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "insufficient deposit for shares".into(),
            });
        }
        self.reserve_x = self.reserve_x.checked_add(dx).ok_or(AmmError::Overflow {
            context: "add_liquidity reserve_x",
        })?;
        self.reserve_y = self.reserve_y.checked_add(dy).ok_or(AmmError::Overflow {
            context: "add_liquidity reserve_y",
        })?;
        self.total_shares = self
            .total_shares
            .checked_add(shares)
            .ok_or(AmmError::Overflow {
                context: "add_liquidity shares",
            })?;
        Ok(shares)
    }

    /// Removes liquidity. Returns `(dx, dy)`, the proportional withdrawal.
    pub fn remove_liquidity(&mut self, shares: i128) -> Result<(i128, i128), AmmError> {
        if shares <= 0 {
            return Err(AmmError::InvalidAmount {
                reason: "shares must be > 0".into(),
            });
        }
        if shares > self.total_shares {
            return Err(AmmError::InsufficientLpShares {
                needed: shares,
                available: self.total_shares,
            });
        }
        let dx = (self.reserve_x * shares) / self.total_shares;
        let dy = (self.reserve_y * shares) / self.total_shares;
        self.reserve_x -= dx;
        self.reserve_y -= dy;
        self.total_shares -= shares;
        Ok((dx, dy))
    }
}

// =============================================================================
// Helpers
// =============================================================================

/// Integer square root via Newton's iteration (unsigned).
fn isqrt_u128(n: u128) -> u128 {
    if n == 0 {
        return 0;
    }
    // Initial guess uses the highest set bit.
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Computes the relative price change in bps.
fn calc_price_impact_bps(before: u64, after: u64) -> i64 {
    if before == 0 {
        return 0;
    }
    let diff = (after as i128) - (before as i128);
    (diff * 10_000 / (before as i128)) as i64
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn pool_creation() {
        let (p, shares) = ConstantProductPool::create(1_000, 4_000, 30).unwrap();
        assert_eq!(p.reserve_x, 1_000);
        assert_eq!(p.reserve_y, 4_000);
        // shares = sqrt(1000 * 4000) = sqrt(4_000_000) = 2000
        assert_eq!(shares, 2_000);
        assert_eq!(p.total_shares, 2_000);
    }

    #[test]
    fn k_invariant_increases_on_swap() {
        // Fees should grow `k`, benefiting LPs.
        let (mut p, _) = ConstantProductPool::create(1_000, 4_000, 30).unwrap();
        let k_before = p.k();
        p.swap_x_to_y(100, 0).unwrap();
        let k_after = p.k();
        assert!(k_after > k_before);
    }

    #[test]
    fn swap_changes_price_impact_positive() {
        let (mut p, _) = ConstantProductPool::create(10_000, 40_000, 30).unwrap();
        // Large buy of Y reduces Y reserve, so mid (`y/x`) decreases.
        let r = p.swap_x_to_y(1_000, 0).unwrap();
        assert!(r.amount_out > 0);
        assert!(r.price_impact_bps != 0);
        assert!(r.mid_after_q64 < r.mid_before_q64);
    }

    #[test]
    fn slippage_protection() {
        let (mut p, _) = ConstantProductPool::create(1_000, 4_000, 30).unwrap();
        // Demand a min_out well above anything achievable.
        let r = p.swap_x_to_y(100, 1_000_000);
        assert!(matches!(r, Err(AmmError::SlippageExceeded { .. })));
    }

    #[test]
    fn liquidity_add_remove_roundtrip() {
        let (mut p, initial_shares) = ConstantProductPool::create(1_000, 4_000, 30).unwrap();
        // Add at the same ratio: dx/x = dy/y = 0.5, total shares should grow by 50%.
        let new_shares = p.add_liquidity(500, 2_000).unwrap();
        assert!(new_shares > 0);
        // Immediately remove the same shares.
        let (dx, dy) = p.remove_liquidity(new_shares).unwrap();
        // Round-trip should approximately preserve the deposit.
        assert!((dx - 500).abs() <= 2);
        assert!((dy - 2_000).abs() <= 2);
        assert_eq!(p.total_shares, initial_shares);
    }

    #[test]
    fn cannot_drain_full_reserve() {
        let (mut p, _) = ConstantProductPool::create(1_000, 4_000, 30).unwrap();
        // Draining the entire Y reserve is impossible: amount_out asymptotically
        // approaches but never reaches `reserve_y`.
        let r = p.swap_x_to_y(10_000_000_000, 0).unwrap();
        assert!(r.amount_out < p.reserve_y + r.amount_out);
    }

    proptest! {
        /// Invariant: `k` is non-decreasing across swaps (because of fees).
        #[test]
        fn k_never_decreases(
            initial_x in 100_i128..1_000_000,
            initial_y in 100_i128..1_000_000,
            swap_amt in 1_i128..50_000,
        ) {
            let (mut p, _) = ConstantProductPool::create(initial_x, initial_y, 30).unwrap();
            let k_before = p.k();
            // Skip cases where amount exceeds reserve_y.
            if let Ok(_r) = p.swap_x_to_y(swap_amt, 0) {
                let k_after = p.k();
                prop_assert!(k_after >= k_before);
            }
        }

        /// Invariant: add followed by removing the same shares preserves price.
        #[test]
        fn add_then_remove_keeps_price_invariant(
            initial_x in 1_000_i128..100_000,
            initial_y in 1_000_i128..100_000,
        ) {
            let (mut p, _) = ConstantProductPool::create(initial_x, initial_y, 30).unwrap();
            let mid_before = p.mid_price_q64();
            let dx = initial_x / 10;
            let dy = initial_y / 10;
            let shares = p.add_liquidity(dx, dy).unwrap();
            let _ = p.remove_liquidity(shares).unwrap();
            let mid_after = p.mid_price_q64();
            // Mid should be virtually unchanged.
            let diff_bps = ((mid_after as i128 - mid_before as i128).abs() * 10_000) / mid_before.max(1) as i128;
            prop_assert!(diff_bps < 100); // < 1% drift due to rounding
        }
    }
}
