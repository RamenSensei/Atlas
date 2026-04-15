"""
ai/marl/parallel_market_env.py — PettingZoo Parallel multi-agent env.

Upgrades the single-agent AtlasMarketEnv to multi-agent.

Design:
- N agents share a single Rust order-gateway instance.
- Each agent has an independent client_id namespace; orders and positions
  are isolated.
- ParallelEnv interface (all agents step simultaneously).
- Suitable for maker-vs-taker / multi-maker competition tournaments.

ParallelEnv vs AEC:
- ParallelEnv: all agents step in lockstep (one submission per step).
- AEC: turn-based.
Market making is naturally parallel - all agents quote at the same time.

To avoid a heavy dependency, this phase ships a lightweight
ParallelEnv-compatible interface and stubs. Switching to PettingZoo proper is
a one-line `from pettingzoo import ParallelEnv` away.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import numpy as np

from ai.rl_env.client import GatewayClient
from ai.rl_env.observation import AgentState, ObservationBuilder
from ai.rl_env.reward import RewardConfig, compute_reward


# =============================================================================
# Config
# =============================================================================


@dataclass
class MultiAgentMarketConfig:
    gateway_addr: str = "127.0.0.1:50051"
    symbol: str = "BTC-USD"
    agent_ids: list[str] = field(default_factory=lambda: ["maker_a", "maker_b", "taker"])
    episode_steps: int = 100
    step_wait_sec: float = 0.05
    quote_size_units: float = 0.1
    max_offset_bps: int = 50
    reward: RewardConfig = field(default_factory=RewardConfig)


# =============================================================================
# MultiAgentMarketEnv
# =============================================================================


class MultiAgentMarketEnv:
    """
    Multi-agent market-making environment (PettingZoo-compatible).

    Usage:
        env = MultiAgentMarketEnv(cfg)
        obs, info = env.reset()  # obs = {agent_id: obs}
        actions = {aid: policy_a(obs[aid]) for aid in env.agents}
        obs, rewards, terms, truncs, info = env.step(actions)
    """

    metadata = {"name": "atlas_market_v0"}

    def __init__(self, cfg: MultiAgentMarketConfig | None = None):
        self.cfg = cfg or MultiAgentMarketConfig()
        self._client: GatewayClient | None = None
        self.possible_agents = list(self.cfg.agent_ids)
        self.agents: list[str] = []
        self._step_count = 0
        self._agent_states: dict[str, AgentState] = {}
        self._obs_builders: dict[str, ObservationBuilder] = {}
        self._open_order_ids: dict[str, list[str]] = {}
        self._high_watermark: dict[str, float] = {}
        self._cumulative_pnl: dict[str, float] = {}
        self._last_book = None

    # -------------------------------------------------------------------------
    # PettingZoo API
    # -------------------------------------------------------------------------

    def reset(self, seed: int | None = None) -> tuple[dict[str, np.ndarray], dict[str, dict]]:
        if self._client is None:
            self._client = GatewayClient.connect(self.cfg.gateway_addr)

        # Cancel any stale orders across agents. The server cannot cancel by
        # client_id prefix, so we track OrderId per agent ourselves.
        for ids in self._open_order_ids.values():
            for oid in ids:
                try:
                    self._client.cancel(oid)
                except Exception:
                    pass

        self.agents = list(self.possible_agents)
        self._step_count = 0
        self._agent_states = {a: AgentState() for a in self.agents}
        self._obs_builders = {a: ObservationBuilder() for a in self.agents}
        self._open_order_ids = {a: [] for a in self.agents}
        self._high_watermark = {a: 0.0 for a in self.agents}
        self._cumulative_pnl = {a: 0.0 for a in self.agents}

        for ob in self._obs_builders.values():
            ob.reset()

        book = self._client.get_book(self.cfg.symbol)
        self._last_book = book
        obs = {
            a: self._obs_builders[a].build(book, self._agent_states[a])
            for a in self.agents
        }
        infos = {a: {} for a in self.agents}
        return obs, infos

    def step(
        self,
        actions: dict[str, np.ndarray],
    ) -> tuple[
        dict[str, np.ndarray],
        dict[str, float],
        dict[str, bool],
        dict[str, bool],
        dict[str, dict],
    ]:
        if self._client is None or self._last_book is None:
            raise RuntimeError("env not reset")

        import time

        # 1) Cancel all open orders from the previous step.
        for aid in self.agents:
            for oid in self._open_order_ids[aid]:
                try:
                    self._client.cancel(oid)
                except Exception:
                    pass
            self._open_order_ids[aid].clear()

        # 2) Each agent submits new quotes based on its action.
        for aid in self.agents:
            if aid not in actions:
                continue
            self._place_quotes(aid, actions[aid])

        # 3) Wait one tick.
        time.sleep(self.cfg.step_wait_sec)

        # 4) Fetch the new book and estimate per-agent PnL delta.
        new_book = self._client.get_book(self.cfg.symbol)

        obs: dict[str, np.ndarray] = {}
        rewards: dict[str, float] = {}
        terms: dict[str, bool] = {}
        truncs: dict[str, bool] = {}
        infos: dict[str, dict] = {}

        self._step_count += 1
        terminated = self._step_count >= self.cfg.episode_steps

        for aid in self.agents:
            # Simplification: each agent's PnL is inventory * mid change.
            pnl_delta = self._estimate_pnl_delta(aid, self._last_book, new_book)
            self._cumulative_pnl[aid] += pnl_delta
            self._high_watermark[aid] = max(
                self._high_watermark[aid], self._cumulative_pnl[aid]
            )

            self._agent_states[aid].realized_pnl = self._cumulative_pnl[aid]
            self._agent_states[aid].time_remaining = max(
                0.0, 1.0 - self._step_count / self.cfg.episode_steps
            )
            self._agent_states[aid].open_orders = len(self._open_order_ids[aid])

            reward, breakdown = compute_reward(
                pnl_delta=pnl_delta,
                inventory=self._agent_states[aid].inventory,
                fills=None,
                book=new_book,
                prev_high_watermark=self._high_watermark[aid],
                current_pnl=self._cumulative_pnl[aid],
                cfg=self.cfg.reward,
                is_terminal=terminated,
            )

            obs[aid] = self._obs_builders[aid].build(new_book, self._agent_states[aid])
            rewards[aid] = float(reward)
            terms[aid] = terminated
            truncs[aid] = False
            infos[aid] = {"reward_breakdown": breakdown}

        self._last_book = new_book
        if terminated:
            self.agents = []
        return obs, rewards, terms, truncs, infos

    def close(self) -> None:
        if self._client is not None:
            for ids in self._open_order_ids.values():
                for oid in ids:
                    try:
                        self._client.cancel(oid)
                    except Exception:
                        pass
            self._client.close()
            self._client = None

    # -------------------------------------------------------------------------
    # Helpers
    # -------------------------------------------------------------------------

    def _place_quotes(self, aid: str, action: np.ndarray) -> None:
        assert self._client is not None and self._last_book is not None
        mid = self._last_book.mid_raw
        if mid is None:
            return

        bid_off, ask_off, bid_frac, ask_frac = action
        max_off = self.cfg.max_offset_bps

        bid_off_bps = float(bid_off) * max_off
        ask_off_bps = float(ask_off) * max_off
        bid_price_raw = int(mid * (1 - bid_off_bps / 10000))
        ask_price_raw = int(mid * (1 + ask_off_bps / 10000))

        bid_qty = self.cfg.quote_size_units * float(bid_frac)
        ask_qty = self.cfg.quote_size_units * float(ask_frac)

        from ai.rl_env.gym_env import _raw_to_decimal_str

        bid_str = _raw_to_decimal_str(bid_price_raw, 8)
        ask_str = _raw_to_decimal_str(ask_price_raw, 8)

        try:
            if bid_qty > 1e-9:
                import uuid
                cid = f"{aid}-{uuid.uuid4().hex[:8]}"
                r = self._client.place_order(
                    "buy", bid_str, f"{bid_qty:.8f}",
                    self.cfg.symbol, "limit", "gtc", client_id=cid,
                )
                if not r.rejected:
                    self._open_order_ids[aid].append(r.order_id_hex)
            if ask_qty > 1e-9:
                import uuid
                cid = f"{aid}-{uuid.uuid4().hex[:8]}"
                r = self._client.place_order(
                    "sell", ask_str, f"{ask_qty:.8f}",
                    self.cfg.symbol, "limit", "gtc", client_id=cid,
                )
                if not r.rejected:
                    self._open_order_ids[aid].append(r.order_id_hex)
        except Exception:
            pass

    def _estimate_pnl_delta(self, aid: str, prev_book, new_book) -> float:
        """Simplified: inventory * mid change."""
        if prev_book.mid_raw is None or new_book.mid_raw is None:
            return 0.0
        prev_mid = prev_book.mid_raw / 1e8
        new_mid = new_book.mid_raw / 1e8
        return self._agent_states[aid].inventory * (new_mid - prev_mid)
