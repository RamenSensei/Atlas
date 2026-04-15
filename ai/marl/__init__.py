"""
ai/marl/__init__.py — Multi-agent reinforcement learning.

Contains:
- parallel_market_env: PettingZoo ParallelEnv-style wrapper for multiple
  agents sharing a Rust gateway.
- tournament: cross-agent matchups and payoff-matrix construction.
"""

from ai.marl.parallel_market_env import (
    MultiAgentMarketEnv,
    MultiAgentMarketConfig,
)

__all__ = ["MultiAgentMarketEnv", "MultiAgentMarketConfig"]
