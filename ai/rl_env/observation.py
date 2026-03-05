"""Order-book feature engineering.

Converts raw :class:`BookSnapshot` plus the agent's own state into a
flat feature vector consumable by RL policies. Features are inspired by
the market microstructure literature:

1. Top-K depth profile (prices and quantities), Cont (2011).
2. Order Flow Imbalance (OFI), Cont (2014).
3. Quoted spread, normalised by mid.
4. Realised volatility over a rolling mid-price window.
5. Book imbalance and total depth.

Domain-specific features remain useful even with a Mamba encoder
upstream; they materially improve sample efficiency relative to a pure
end-to-end approach.
"""

from __future__ import annotations

import math
from collections import deque
from dataclasses import dataclass, field
from typing import Sequence

import numpy as np

from ai.rl_env.client import BookSnapshot, Level

# scale=8 factor (matches the Rust core-types convention)
_SCALE = 10**8

DEFAULT_DEPTH = 10
DEFAULT_VOL_WINDOW = 32


# =============================================================================
# Re-export with a friendlier name
# =============================================================================

OrderBookSnapshot = BookSnapshot


# =============================================================================
# AgentState
# =============================================================================


@dataclass
class AgentState:
    """The agent's own state (inventory, remaining time, risk budget)."""

    inventory: float = 0.0          # signed quantity
    cash: float = 0.0               # USD, derived from raw / 1e8
    realized_pnl: float = 0.0
    open_orders: int = 0
    time_remaining: float = 1.0     # remaining episode fraction in [0, 1]
    risk_budget_remaining: float = 1.0


# =============================================================================
# ObservationBuilder
# =============================================================================


@dataclass
class ObservationBuilder:
    """Build a flat feature vector from a book snapshot and agent state.

    Feature layout (default ``depth=10``)::

        [0..9]    bid prices (relative to mid)
        [10..19]  bid quantities (log1p)
        [20..29]  ask prices (relative to mid)
        [30..39]  ask quantities (log1p)
        [40]      spread (relative to mid)
        [41]      order flow imbalance
        [42]      realised volatility (rolling window)
        [43]      book imbalance (bid_total / total)
        [44]      log1p(total depth)
        [45]      inventory_normalized
        [46]      time_remaining
        [47]      risk_budget_remaining
        [48]      log1p(open_orders)
        [49]      realized_pnl_normalized

    Total dimension = ``4 * depth + 10``.
    """

    depth: int = DEFAULT_DEPTH
    vol_window: int = DEFAULT_VOL_WINDOW
    inventory_normalizer: float = 10.0

    # Internal state for realised vol / OFI deltas.
    _mid_history: deque[float] = field(default_factory=lambda: deque(maxlen=64))
    _prev_book_bid_total: float = 0.0
    _prev_book_ask_total: float = 0.0

    @property
    def feature_dim(self) -> int:
        return 4 * self.depth + 10

    def reset(self) -> None:
        self._mid_history.clear()
        self._prev_book_bid_total = 0.0
        self._prev_book_ask_total = 0.0

    def build(self, book: BookSnapshot, agent: AgentState) -> np.ndarray:
        """Build the feature vector for one snapshot + agent state."""
        mid = self._mid_or_fallback(book)
        self._mid_history.append(mid)

        bid_p, bid_q = self._depth_arrays(book.bids, mid, side=+1)
        ask_p, ask_q = self._depth_arrays(book.asks, mid, side=-1)

        spread = self._spread(book, mid)
        ofi = self._ofi(book)
        rvol = self._realized_vol()
        imbalance = self._book_imbalance(book)
        total_depth = self._log_total_depth(book)

        inv_norm = agent.inventory / self.inventory_normalizer
        time_rem = agent.time_remaining
        risk = agent.risk_budget_remaining
        open_orders_log = math.log1p(max(0, agent.open_orders))
        realized_pnl_norm = agent.realized_pnl / (mid * self.inventory_normalizer + 1.0)

        return np.concatenate(
            [
                bid_p, bid_q, ask_p, ask_q,
                np.array([
                    spread, ofi, rvol, imbalance, total_depth,
                    inv_norm, time_rem, risk, open_orders_log, realized_pnl_norm,
                ], dtype=np.float32),
            ]
        ).astype(np.float32)

    # -------------------------------------------------------------------------
    # Sub-features
    # -------------------------------------------------------------------------

    def _mid_or_fallback(self, book: BookSnapshot) -> float:
        mid_raw = book.mid_raw
        if mid_raw is not None:
            return mid_raw / _SCALE
        if book.best_bid:
            return book.best_bid.price_raw / _SCALE
        if book.best_ask:
            return book.best_ask.price_raw / _SCALE
        # Completely empty book: fall back to most recent mid or 0.
        return self._mid_history[-1] if self._mid_history else 0.0

    def _depth_arrays(
        self, levels: Sequence[Level], mid: float, side: int
    ) -> tuple[np.ndarray, np.ndarray]:
        """First ``depth`` levels, prices relative to mid and log1p qtys.

        Price is normalised as ``(price - mid) / mid`` so features are
        comparable across BTC / ETH / etc. Quantities are log1p to tame
        the heavy tail. The sign of the bid array is flipped so that
        both sides are represented as positive distances from mid.
        """
        prices = np.zeros(self.depth, dtype=np.float32)
        qtys = np.zeros(self.depth, dtype=np.float32)
        for i in range(min(self.depth, len(levels))):
            lvl = levels[i]
            p = lvl.price_raw / _SCALE
            q = lvl.qty_raw / _SCALE
            prices[i] = (p - mid) / mid if mid > 0 else 0.0
            qtys[i] = math.log1p(q)
        if side == +1:  # bid
            prices = -prices
        return prices, qtys

    def _spread(self, book: BookSnapshot, mid: float) -> float:
        s_raw = book.spread_raw
        if s_raw is None or mid <= 0:
            return 0.0
        return (s_raw / _SCALE) / mid

    def _ofi(self, book: BookSnapshot) -> float:
        """Order flow imbalance from top-of-book quantities."""
        if not (book.best_bid and book.best_ask):
            return 0.0
        b = book.best_bid.qty_raw / _SCALE
        a = book.best_ask.qty_raw / _SCALE
        denom = b + a
        return (b - a) / denom if denom > 1e-9 else 0.0

    def _realized_vol(self) -> float:
        """Standard deviation of log returns over the rolling window."""
        if len(self._mid_history) < 3:
            return 0.0
        mids = list(self._mid_history)[-self.vol_window:]
        rets = np.diff(np.log(np.maximum(np.array(mids), 1e-9)))
        return float(rets.std())

    def _book_imbalance(self, book: BookSnapshot) -> float:
        """``bid_total / (bid_total + ask_total)`` over the full book, in [0, 1]."""
        bid_total = sum(l.qty_raw for l in book.bids) / _SCALE
        ask_total = sum(l.qty_raw for l in book.asks) / _SCALE
        denom = bid_total + ask_total
        return bid_total / denom if denom > 1e-9 else 0.5

    def _log_total_depth(self, book: BookSnapshot) -> float:
        total = sum(l.qty_raw for l in book.bids) + sum(l.qty_raw for l in book.asks)
        return math.log1p(total / _SCALE)
