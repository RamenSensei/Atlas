"""Atlas-MARS Gymnasium environment.

Exports
-------
- :class:`AtlasMarketEnv` — single-agent Gymnasium 1.0+ environment.
- :class:`ObservationBuilder` — order book feature engineering.
- :func:`compute_reward` — multi-objective reward (PnL minus risk penalties).
- :class:`GatewayClient` — gRPC client for the Rust ``order-gateway``.
"""

from ai.rl_env.client import GatewayClient
from ai.rl_env.gym_env import AtlasMarketEnv
from ai.rl_env.observation import ObservationBuilder, OrderBookSnapshot
from ai.rl_env.reward import RewardConfig, compute_reward

__all__ = [
    "AtlasMarketEnv",
    "GatewayClient",
    "ObservationBuilder",
    "OrderBookSnapshot",
    "RewardConfig",
    "compute_reward",
]
