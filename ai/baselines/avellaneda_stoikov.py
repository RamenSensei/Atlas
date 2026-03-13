"""Avellaneda-Stoikov (2008) market-making baseline.

Reference
---------
Avellaneda, M. & Stoikov, S. (2008). "High-frequency trading in a limit
order book". Quantitative Finance, 8(3): 217-224.

Despite its age, AS remains a standard sanity check / risk override in
production market making and a required baseline in academic RL papers.
It is also a clear illustration of why optimal quotes must be skewed by
inventory.

Model
-----
The paper assumes a Brownian mid price with volatility sigma, a Poisson
order arrival rate ``lambda(delta) = A exp(-k delta)`` and a CARA agent
with risk aversion gamma over a finite horizon ``T``.

Reservation price (inventory-skewed mid)::

    r(t, s, q) = s - q * gamma * sigma^2 * (T - t)

Optimal total spread::

    delta_bid + delta_ask = gamma * sigma^2 * (T - t)
                          + (2 / gamma) * ln(1 + gamma / k)

Quotes are ``bid = r - delta_bid`` and ``ask = r + delta_ask``. When
inventory ``q > 0`` the reservation price moves below mid, shifting the
quotes down and biasing the agent toward selling.
"""

from __future__ import annotations

from collections import deque
from dataclasses import dataclass

import numpy as np

from ai.rl_env.client import BookSnapshot


# =============================================================================
# Config
# =============================================================================


@dataclass
class AvellanedaStoikovConfig:
    """AS hyperparameters."""

    gamma: float = 0.01           # risk aversion
    k: float = 1.5                # arrival-rate decay
    vol_window: int = 32          # window for sigma^2 estimation
    inventory_normalizer: float = 1.0
    horizon_steps: int = 200      # used to estimate remaining time T - t
    min_offset_bps: float = 1.0   # floor on the quote offset
    quote_size: float = 0.1


# =============================================================================
# Agent
# =============================================================================


class AvellanedaStoikovAgent:
    """Classic AS market-making agent.

    Example
    -------
    >>> agent = AvellanedaStoikovAgent(cfg)
    >>> agent.reset()
    >>> bid_bps, ask_bps, bid_sz, ask_sz = agent.act(book, inventory=q, step=t)
    """

    def __init__(self, cfg: AvellanedaStoikovConfig | None = None):
        self.cfg = cfg or AvellanedaStoikovConfig()
        self._mid_history: deque[float] = deque(maxlen=self.cfg.vol_window * 4)

    def reset(self) -> None:
        self._mid_history.clear()

    def act(
        self,
        book: BookSnapshot,
        inventory: float,
        step: int,
    ) -> tuple[float, float, float, float]:
        """Compute the AS quote.

        Returns
        -------
        (bid_offset_bps, ask_offset_bps, bid_size, ask_size)
            Offsets are bps from mid (positive = further from mid).
        """
        cfg = self.cfg

        if book.mid_raw is None:
            return 0.0, 0.0, 0.0, 0.0

        mid = book.mid_raw / 1e8
        self._mid_history.append(mid)

        # sigma^2 estimated from recent log returns.
        if len(self._mid_history) < 3:
            sigma2 = 1e-6
        else:
            mids = np.array(self._mid_history, dtype=np.float64)
            log_rets = np.diff(np.log(np.maximum(mids, 1e-9)))
            sigma2 = float(log_rets.var())

        # Remaining episode fraction in [0, 1].
        tau = max(0.0, 1.0 - step / cfg.horizon_steps)

        # 1) Reservation price offset relative to mid.
        q = inventory / cfg.inventory_normalizer
        r_offset = -q * cfg.gamma * sigma2 * tau * mid

        # 2) Half spread.
        spread = cfg.gamma * sigma2 * tau + (2.0 / cfg.gamma) * np.log1p(cfg.gamma / cfg.k)
        # Paper's spread is in price units; we express offsets in bps from
        # mid so scale by 5000 (= 0.5 * 10000) and apply the bps floor.
        half_spread_bps = max(spread * 5000.0, cfg.min_offset_bps)

        r_offset_bps = (r_offset / mid) * 10000.0 if mid > 0 else 0.0

        # Env convention: bid_offset > 0 places bid below mid; ask_offset
        # > 0 places ask above mid. Skew by the reservation price offset.
        bid_off = half_spread_bps - r_offset_bps
        ask_off = half_spread_bps + r_offset_bps

        bid_off = max(cfg.min_offset_bps, bid_off)
        ask_off = max(cfg.min_offset_bps, ask_off)

        return float(bid_off), float(ask_off), cfg.quote_size, cfg.quote_size

    def act_as_rl_action(
        self,
        book: BookSnapshot,
        inventory: float,
        step: int,
        max_offset_bps: float = 50.0,
        max_size_units: float = 0.1,
    ) -> np.ndarray:
        """Return the AS quote in :class:`AtlasMarketEnv` action format.

        The env expects ``[bid_off, ask_off, bid_frac, ask_frac]`` with
        offsets in ``[-1, 1]`` and sizes in ``[0, 1]``.
        """
        bid_off, ask_off, bid_size, ask_size = self.act(book, inventory, step)
        return np.array(
            [
                np.clip(bid_off / max_offset_bps, -1.0, 1.0),
                np.clip(ask_off / max_offset_bps, -1.0, 1.0),
                np.clip(bid_size / max_size_units, 0.0, 1.0),
                np.clip(ask_size / max_size_units, 0.0, 1.0),
            ],
            dtype=np.float32,
        )
