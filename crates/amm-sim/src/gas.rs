// =============================================================================
// crates/amm-sim/src/gas.rs — gas cost model
// -----------------------------------------------------------------------------
// AMM arbitrage strategies cannot ignore gas:
//   - Ethereum L1: swap ~150k gas; at 100 gwei that is ~0.015 ETH, ~$30
//   - L2 (Arbitrum/Optimism/Base): ~$0.10 - $1.00
//   - Solana: ~$0.001
//
// If the arbitrage spread is smaller than the gas cost the trade is a loss,
// so any RL agent needs to model gas in order to learn a sensible policy.
//
// This module provides a simple `GasEstimator`:
//   - chain-aware base fee (L1/L2/Solana),
//   - swap complexity (simple, multi-hop, flash loan, etc.),
//   - returns the USD-equivalent cost (in token Y units).
// =============================================================================

use serde::{Deserialize, Serialize};

/// Chain identifier (simplified).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChainId {
    /// Ethereum mainnet (L1).
    EthereumMainnet,
    /// L2 (Arbitrum, Optimism, Base, etc.).
    L2,
    /// Solana (very low gas).
    Solana,
    /// Polygon.
    Polygon,
    /// Other / user-defined.
    Other,
}

/// Gas configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GasConfig {
    /// Target chain.
    pub chain: ChainId,
    /// Base fee in gwei (1e-9 ETH).
    pub base_fee_gwei: f64,
    /// Priority tip in gwei.
    pub priority_fee_gwei: f64,
    /// Current ETH price in USD.
    pub eth_usd: f64,
    /// Current SOL price in USD (used on Solana).
    pub sol_usd: f64,
}

impl GasConfig {
    /// Typical L1 settings (2025 baseline).
    pub fn ethereum_typical() -> Self {
        Self {
            chain: ChainId::EthereumMainnet,
            base_fee_gwei: 30.0,
            priority_fee_gwei: 2.0,
            eth_usd: 3500.0,
            sol_usd: 200.0,
        }
    }

    /// Typical L2 settings (Arbitrum and friends).
    pub fn l2_typical() -> Self {
        Self {
            chain: ChainId::L2,
            base_fee_gwei: 0.1,
            priority_fee_gwei: 0.01,
            eth_usd: 3500.0,
            sol_usd: 200.0,
        }
    }
}

// =============================================================================
// GasEstimator
// =============================================================================

/// Gas usage estimator.
#[derive(Debug, Clone)]
pub struct GasEstimator {
    /// Chain and fee configuration used for estimates.
    pub cfg: GasConfig,
}

impl GasEstimator {
    /// Constructs an estimator with the given configuration.
    pub fn new(cfg: GasConfig) -> Self {
        Self { cfg }
    }

    /// Returns the approximate gas units consumed by `complexity`.
    #[must_use]
    pub fn swap_gas_units(&self, complexity: SwapComplexity) -> u64 {
        match (self.cfg.chain, complexity) {
            // Solana uses lamports; we approximate via a gas-equivalent.
            (ChainId::Solana, _) => 5_000,
            (_, SwapComplexity::SimpleSwap) => 150_000,
            (_, SwapComplexity::MultiHop) => 250_000,
            (_, SwapComplexity::FlashLoan) => 400_000,
            (_, SwapComplexity::AddLiquidity) => 200_000,
            (_, SwapComplexity::RemoveLiquidity) => 180_000,
        }
    }

    /// USD cost for a single transaction of the given complexity.
    #[must_use]
    pub fn estimate_swap_usd(&self, complexity: SwapComplexity) -> f64 {
        let gas = self.swap_gas_units(complexity);
        match self.cfg.chain {
            ChainId::Solana => {
                // Solana: ~5k gas units corresponds to ~5e-6 SOL.
                let sol = gas as f64 * 1e-9;
                sol * self.cfg.sol_usd
            }
            _ => {
                // EVM: gas * (base + priority) * ETH price.
                let total_gwei = (self.cfg.base_fee_gwei + self.cfg.priority_fee_gwei) * gas as f64;
                let eth = total_gwei * 1e-9;
                eth * self.cfg.eth_usd
            }
        }
    }
}

/// Swap complexity tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SwapComplexity {
    /// Single-pool V2 swap.
    SimpleSwap,
    /// Multi-hop (through 2-3 pools).
    MultiHop,
    /// Flash-loan arbitrage (borrow + two swaps + repay).
    FlashLoan,
    /// Add liquidity.
    AddLiquidity,
    /// Remove liquidity.
    RemoveLiquidity,
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l1_swap_cost_around_25_usd() {
        let est = GasEstimator::new(GasConfig::ethereum_typical());
        let cost = est.estimate_swap_usd(SwapComplexity::SimpleSwap);
        // 150k * 32 gwei * 3500 USD/ETH ≈ $16.8.
        assert!(cost > 5.0 && cost < 100.0, "L1 cost was {cost}");
    }

    #[test]
    fn l2_swap_much_cheaper() {
        let l1 = GasEstimator::new(GasConfig::ethereum_typical())
            .estimate_swap_usd(SwapComplexity::SimpleSwap);
        let l2 = GasEstimator::new(GasConfig::l2_typical())
            .estimate_swap_usd(SwapComplexity::SimpleSwap);
        assert!(l2 < l1 / 50.0, "L2 should be 50x+ cheaper");
    }

    #[test]
    fn solana_is_cheapest() {
        let mut cfg = GasConfig::ethereum_typical();
        cfg.chain = ChainId::Solana;
        let est = GasEstimator::new(cfg);
        let cost = est.estimate_swap_usd(SwapComplexity::SimpleSwap);
        assert!(cost < 0.01);
    }

    #[test]
    fn flash_loan_costs_more() {
        let est = GasEstimator::new(GasConfig::ethereum_typical());
        let s = est.estimate_swap_usd(SwapComplexity::SimpleSwap);
        let f = est.estimate_swap_usd(SwapComplexity::FlashLoan);
        assert!(f > s);
    }
}
