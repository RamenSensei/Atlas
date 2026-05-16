"""
ai/web3/__init__.py — Web3 / DEX extensions.

Provides:
- CPMM: Python re-implementation of the V2 AMM (avoids Rust FFI overhead).
- CexDexArbitrageur: cross CEX-DEX arbitrage agent (gas + slippage aware).
- SandwichAttacker: MEV sandwich-attack simulator.
- BatchAuction: CoW Swap-style uniform-clearing batch settlement (anti-MEV).
"""

from ai.web3.amm_py import ConstantProductPool, impermanent_loss_pct
from ai.web3.arbitrage import ArbitrageOpportunity, CexDexArbitrageur
from ai.web3.batch_auction import BatchAuction, BatchOrder
from ai.web3.sandwich import SandwichAttacker, SandwichResult

__all__ = [
    "ArbitrageOpportunity",
    "BatchAuction",
    "BatchOrder",
    "CexDexArbitrageur",
    "ConstantProductPool",
    "SandwichAttacker",
    "SandwichResult",
    "impermanent_loss_pct",
]
