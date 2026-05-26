// =============================================================================
// crates/amm-sim/src/lib.rs — AMM simulator entry point
// -----------------------------------------------------------------------------
// Implements the two AMM models used elsewhere in the workspace:
//
// 1. Uniswap V2 (CPMM): `x * y = k`
//    - Liquidity spread over all prices in `(0, inf)`
//    - Low capital efficiency (most liquidity sits far from the active price)
//    - Robust and simple; well suited to long-tail tokens
//
// 2. Uniswap V3 (simplified): tick-based concentrated liquidity
//    - LP chooses a range `[p_a, p_b]`; liquidity is active only in range
//    - ~4000x capital efficiency on the same notional
//    - Adds virtual reserves, cross-tick liquidity, and fee tiers
//
// Used by Atlas-MARS for LP/arbitrage RL agents, sandwich-attack simulation,
// and CEX-DEX cross-market arbitrage.
//
// Precision matches the Rust core (`i64` raw scale). Real DeFi uses 256-bit
// fixed point (Q64.96); for production use see `ethers-rs` or `uint`.
// =============================================================================

#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_precision_loss)]

//! # `amm-sim` — Uniswap-style AMM simulation
//!
//! Two AMM models are provided:
//! - [`ConstantProductPool`] — Uniswap V2 style, `x * y = k`
//! - [`ConcentratedLiquidityPool`] — Uniswap V3 style, tick-based (simplified)
//!
//! Plus helpers:
//! - [`LpPosition`] — LP position tracking and impermanent-loss accounting
//! - [`gas`] — gas-cost model with L1/L2 presets
//! - slippage/price-impact estimation via [`ConstantProductPool::quote_x_to_y`]

/// V3 concentrated liquidity (simplified).
pub mod concentrated;
/// V2 constant-product AMM.
pub mod cpmm;
/// Error types.
pub mod error;
/// Gas cost model.
pub mod gas;
/// LP positions and impermanent loss.
pub mod lp;

pub use concentrated::{ConcentratedLiquidityPool, Tick, TickRange};
pub use cpmm::{ConstantProductPool, SwapResult};
pub use error::AmmError;
pub use gas::{ChainId, GasConfig, GasEstimator};
pub use lp::{impermanent_loss_pct, LpPosition};
