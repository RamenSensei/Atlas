"""Gymnasium 1.0+ environment for single-agent market making.

Wraps the Rust ``order-gateway`` as a standard Gymnasium env so that
SB3, Ray, or custom trainers can target it directly.

Episode loop
------------
Each ``step`` cancels the previous step's open orders, places new
bid/ask quotes derived from ``action``, waits a configurable interval
for the book to evolve, computes fills + reward and returns the next
observation.

The gateway does not expose a ``reset`` RPC (avoiding administrative
endpoints on the hot path). We approximate ``reset`` by cancelling our
open orders; for a true reset, run a dedicated sandbox gateway.
"""

from __future__ import annotations

import time
from dataclasses import dataclass
from typing import Any

import gymnasium as gym
import numpy as np
from gymnasium import spaces

from ai.rl_env.client import BookSnapshot, ExecResult, GatewayClient
from ai.rl_env.observation import AgentState, ObservationBuilder
from ai.rl_env.reward import FillSummary, RewardConfig, compute_reward


# =============================================================================
# Config
# =============================================================================


@dataclass
class EnvConfig:
    """Environment hyperparameters."""

    gateway_addr: str = "127.0.0.1:50051"
    symbol: str = "BTC-USD"
    episode_steps: int = 200
    # Wall-clock wait between steps, letting the book evolve.
    step_wait_sec: float = 0.05
    quote_size_units: float = 0.1
    # Quote offsets are clipped to +/- this many bps.
    max_offset_bps: int = 50
    # Whether to cancel our own open orders on reset.
    cancel_on_reset: bool = True
    reward: RewardConfig = None  # type: ignore[assignment]

    def __post_init__(self):
        if self.reward is None:
            self.reward = RewardConfig()


# =============================================================================
# AtlasMarketEnv
# =============================================================================


class AtlasMarketEnv(gym.Env):
    """Single-agent market-making environment.

    Observation
    -----------
    ``Box(shape=(feature_dim,), dtype=float32)`` — see
    :class:`ai.rl_env.observation.ObservationBuilder` for the feature
    layout.

    Action
    ------
    ``Box(shape=(4,), dtype=float32)``::

        [0] bid_offset    in [-1, 1] -> [-max_offset_bps, +max_offset_bps] bps
        [1] ask_offset    in [-1, 1]
        [2] bid_size_frac in [0, 1]   (0 = do not place a bid)
        [3] ask_size_frac in [0, 1]
    """

    metadata = {"render_modes": []}

    def __init__(self, cfg: EnvConfig | None = None):
        super().__init__()
        self.cfg = cfg or EnvConfig()
        self._client: GatewayClient | None = None
        self._obs_builder = ObservationBuilder()
        self._agent_state = AgentState()
        self._open_order_ids: list[str] = []
        self._step_count = 0
        self._prev_pnl = 0.0
        self._high_watermark = 0.0
        self._last_book: BookSnapshot | None = None

        self.observation_space = spaces.Box(
            low=-np.inf, high=np.inf,
            shape=(self._obs_builder.feature_dim,), dtype=np.float32,
        )
        self.action_space = spaces.Box(
            low=np.array([-1.0, -1.0, 0.0, 0.0], dtype=np.float32),
            high=np.array([1.0, 1.0, 1.0, 1.0], dtype=np.float32),
            dtype=np.float32,
        )

    # -------------------------------------------------------------------------
    # Gym API
    # -------------------------------------------------------------------------

    def reset(self, *, seed: int | None = None, options: dict | None = None) -> tuple[np.ndarray, dict]:
        super().reset(seed=seed)

        if self._client is None:
            self._client = GatewayClient.connect(self.cfg.gateway_addr)

        if self.cfg.cancel_on_reset:
            for oid in list(self._open_order_ids):
                try:
                    self._client.cancel(oid)
                except Exception:
                    pass  # already filled or cancelled
            self._open_order_ids.clear()

        self._obs_builder.reset()
        self._agent_state = AgentState(time_remaining=1.0)
        self._step_count = 0
        self._prev_pnl = 0.0
        self._high_watermark = 0.0

        book = self._client.get_book(self.cfg.symbol)
        self._last_book = book
        obs = self._obs_builder.build(book, self._agent_state)
        info: dict[str, Any] = {"book": book}
        return obs, info

    def step(self, action: np.ndarray) -> tuple[np.ndarray, float, bool, bool, dict]:
        if self._client is None:
            raise RuntimeError("env not reset")
        assert self._last_book is not None

        # 1) Cancel the previous step's quotes.
        for oid in list(self._open_order_ids):
            try:
                self._client.cancel(oid)
            except Exception:
                pass
        self._open_order_ids.clear()

        # 2) Place new quotes from the action vector.
        bid_offset, ask_offset, bid_size, ask_size = action
        self._place_quotes(bid_offset, ask_offset, bid_size, ask_size)

        # 3) Wait for the book to evolve.
        time.sleep(self.cfg.step_wait_sec)

        # 4) Fetch new book and estimate PnL (mark-to-market on inventory).
        new_book = self._client.get_book(self.cfg.symbol)
        pnl_delta, fills = self._estimate_pnl_and_fills(self._last_book, new_book)
        self._prev_pnl += pnl_delta
        self._high_watermark = max(self._high_watermark, self._prev_pnl)

        self._step_count += 1
        self._agent_state.time_remaining = max(
            0.0, 1.0 - self._step_count / self.cfg.episode_steps
        )
        self._agent_state.realized_pnl = self._prev_pnl
        self._agent_state.open_orders = len(self._open_order_ids)

        terminated = self._step_count >= self.cfg.episode_steps
        truncated = False

        reward, breakdown = compute_reward(
            pnl_delta=pnl_delta,
            inventory=self._agent_state.inventory,
            fills=fills,
            book=new_book,
            prev_high_watermark=self._high_watermark,
            current_pnl=self._prev_pnl,
            cfg=self.cfg.reward,
            is_terminal=terminated,
        )

        self._last_book = new_book
        obs = self._obs_builder.build(new_book, self._agent_state)
        info = {"book": new_book, "reward_breakdown": breakdown, "fills": fills}
        return obs, float(reward), terminated, truncated, info

    def close(self) -> None:
        if self._client is not None:
            try:
                for oid in list(self._open_order_ids):
                    self._client.cancel(oid)
            except Exception:
                pass
            self._client.close()
            self._client = None

    # -------------------------------------------------------------------------
    # Helpers
    # -------------------------------------------------------------------------

    def _place_quotes(
        self, bid_offset: float, ask_offset: float, bid_frac: float, ask_frac: float
    ) -> None:
        assert self._client is not None and self._last_book is not None
        mid = self._last_book.mid_raw
        if mid is None:
            return

        max_off = self.cfg.max_offset_bps
        bid_off_bps = float(bid_offset) * max_off
        ask_off_bps = float(ask_offset) * max_off

        bid_price_raw = int(mid * (1 - bid_off_bps / 10000))
        ask_price_raw = int(mid * (1 + ask_off_bps / 10000))

        bid_str = _raw_to_decimal_str(bid_price_raw, scale=8)
        ask_str = _raw_to_decimal_str(ask_price_raw, scale=8)
        bid_qty = self.cfg.quote_size_units * float(bid_frac)
        ask_qty = self.cfg.quote_size_units * float(ask_frac)

        try:
            if bid_qty > 1e-9:
                r = self._client.place_order(
                    "buy", bid_str, f"{bid_qty:.8f}",
                    self.cfg.symbol, order_type="limit", tif="gtc",
                )
                if not r.rejected:
                    self._open_order_ids.append(r.order_id_hex)
            if ask_qty > 1e-9:
                r = self._client.place_order(
                    "sell", ask_str, f"{ask_qty:.8f}",
                    self.cfg.symbol, order_type="limit", tif="gtc",
                )
                if not r.rejected:
                    self._open_order_ids.append(r.order_id_hex)
        except Exception:
            pass  # network hiccup; drop this step

    def _estimate_pnl_and_fills(
        self, prev_book: BookSnapshot, new_book: BookSnapshot
    ) -> tuple[float, list[FillSummary]]:
        """Approximate PnL change from mark-to-market on inventory.

        Real deployments should subscribe to the fill stream on a
        separate thread; this simplification suffices for synthetic
        training environments.
        """
        if prev_book.mid_raw is None or new_book.mid_raw is None:
            return 0.0, []
        prev_mid = prev_book.mid_raw / 1e8
        new_mid = new_book.mid_raw / 1e8
        pnl_delta = self._agent_state.inventory * (new_mid - prev_mid)
        return pnl_delta, []


def _raw_to_decimal_str(raw: int, scale: int) -> str:
    """Convert a raw fixed-point integer to a decimal string.

    Example (``scale=8``): ``5000012345678 -> "50000.12345678"``.
    """
    if raw < 0:
        return "-" + _raw_to_decimal_str(-raw, scale)
    factor = 10**scale
    int_part = raw // factor
    frac_part = raw % factor
    return f"{int_part}.{frac_part:0{scale}d}"
