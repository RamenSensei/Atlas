"""Volume-Weighted Average Price (VWAP) execution baseline.

VWAP splits a parent order in proportion to a historical volume
profile ``v_1, ..., v_N``:

    weight_i = v_i / sum_j v_j
    qty_i    = total_qty * weight_i

The intuition is to trade more when liquidity is high and less when it
is thin, reducing market impact relative to TWAP.

This implementation uses a synthetic U-shaped profile that approximates
the typical equity / crypto session shape (heavy volume at open and
close). In production the profile should be estimated from the past
~30 sessions at the same intraday time.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np


@dataclass
class VWAPConfig:
    """VWAP hyperparameters."""

    total_qty: float = 1.0
    total_steps: int = 100
    side: str = "buy"
    # Larger values make the U-shape more pronounced.
    u_shape_strength: float = 2.0
    aggressive_bps: float = 5.0
    max_offset_bps_env: float = 50.0
    max_size_units_env: float = 0.1


class VWAPAgent:
    """VWAP execution agent backed by a synthetic U-shaped volume profile."""

    def __init__(self, cfg: VWAPConfig | None = None):
        self.cfg = cfg or VWAPConfig()
        self._profile = self._build_u_profile()
        self.executed = 0.0
        self._step_qty = 0.0

    def reset(self) -> None:
        self.executed = 0.0

    def _build_u_profile(self) -> np.ndarray:
        """Build a U-shaped volume profile normalised to sum to one."""
        N = self.cfg.total_steps
        t = np.linspace(-1, 1, N)
        w = np.exp(self.cfg.u_shape_strength * t**2)
        w = w / w.sum()
        return w

    def act_as_rl_action(self, step: int) -> np.ndarray:
        cfg = self.cfg
        if step >= cfg.total_steps:
            return np.zeros(4, dtype=np.float32)
        qty_this_step = cfg.total_qty * self._profile[step]
        remaining = max(0.0, cfg.total_qty - self.executed)
        qty = min(qty_this_step, remaining)
        self.executed += qty

        size_frac = float(np.clip(qty / cfg.max_size_units_env, 0.0, 1.0))
        if cfg.side == "buy":
            return np.array(
                [-cfg.aggressive_bps / cfg.max_offset_bps_env, 0.0, size_frac, 0.0],
                dtype=np.float32,
            )
        else:
            return np.array(
                [0.0, -cfg.aggressive_bps / cfg.max_offset_bps_env, 0.0, size_frac],
                dtype=np.float32,
            )
