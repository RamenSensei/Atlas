"""Time-Weighted Average Price (TWAP) execution baseline.

Splits a parent order of size ``Q`` into ``N`` equal child orders sent
on a uniform time schedule (``qty_i = Q / N``, ``time_i = i T / N``).

TWAP is the simplest possible execution algorithm — it ignores volume,
volatility, spread and short-term price drift — but remains widely used
as a regulatory "reasonable execution" baseline. Any RL execution agent
worth deploying must outperform TWAP on implementation shortfall (IS)
and slippage.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np


# =============================================================================
# Config
# =============================================================================


@dataclass
class TWAPConfig:
    """TWAP hyperparameters."""

    total_qty: float = 1.0
    total_steps: int = 100
    side: str = "buy"  # "buy" or "sell"
    # Aggressiveness used to cross the spread on every child order.
    aggressive_bps: float = 5.0
    max_offset_bps_env: float = 50.0
    max_size_units_env: float = 0.1


# =============================================================================
# Agent
# =============================================================================


class TWAPAgent:
    """TWAP execution agent.

    Emits ``qty_per_step = total_qty / total_steps`` as an IOC order on
    each step.
    """

    def __init__(self, cfg: TWAPConfig | None = None):
        self.cfg = cfg or TWAPConfig()
        self.executed = 0.0

    def reset(self) -> None:
        self.executed = 0.0

    @property
    def qty_per_step(self) -> float:
        return self.cfg.total_qty / max(self.cfg.total_steps, 1)

    def act_as_rl_action(self, step: int) -> np.ndarray:
        """Return the action vector in :class:`AtlasMarketEnv` format.

        TWAP is single-sided. We cross the spread by a small fixed
        offset to guarantee fills: a negative ``bid_offset`` quotes
        above mid (to cross the ask) when buying, and symmetrically for
        selling.
        """
        cfg = self.cfg
        remaining = max(0.0, cfg.total_qty - self.executed)
        if remaining <= 0:
            return np.zeros(4, dtype=np.float32)
        qty = min(self.qty_per_step, remaining)
        self.executed += qty

        size_frac = qty / cfg.max_size_units_env
        size_frac = float(np.clip(size_frac, 0.0, 1.0))

        if cfg.side == "buy":
            bid_off_norm = -cfg.aggressive_bps / cfg.max_offset_bps_env
            ask_off_norm = 0.0
            return np.array([bid_off_norm, ask_off_norm, size_frac, 0.0], dtype=np.float32)
        else:
            return np.array([0.0, -cfg.aggressive_bps / cfg.max_offset_bps_env, 0.0, size_frac], dtype=np.float32)
