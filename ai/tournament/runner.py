"""
ai/tournament/runner.py — Cross-strategy tournament runner.

Runs round-robin pair-wise matches:
- Strategy pool = [TWAP, VWAP, AS, RL_v1, RL_v2, ...]
- Each pair (i, j) plays N episodes.
- Records (avg_reward_i, avg_reward_j) per pair.
- Builds the empirical payoff matrix consumed by PSRO.

Dependencies:
- Requires the Rust order-gateway when using the real env.
- Uses a single MultiAgentMarketEnv instance (shared gateway).

Typical usage:
    from ai.tournament.runner import run_pairwise_tournament
    from ai.baselines import TWAPAgent, VWAPAgent, AvellanedaStoikovAgent

    strategies = {
        "twap":   TWAPAgent(),
        "vwap":   VWAPAgent(),
        "as":     AvellanedaStoikovAgent(),
    }
    result = run_pairwise_tournament(
        strategies, n_episodes_per_pair=10, episode_steps=50,
    )
    print(result.payoff_matrix)
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import numpy as np


# =============================================================================
# Result dataclass
# =============================================================================


@dataclass
class TournamentResult:
    """Tournament summary."""

    strategy_names: list[str]
    payoff_p1: np.ndarray   # (n, n) - row strategy plays player 1
    payoff_p2: np.ndarray
    raw_rewards: dict[tuple[str, str], list[tuple[float, float]]] = field(default_factory=dict)

    def n(self) -> int:
        return len(self.strategy_names)

    def to_payoff_matrix(self):
        """Return as game_theory.PayoffMatrix."""
        from ai.game_theory.payoff_matrix import PayoffMatrix
        return PayoffMatrix(self.payoff_p1, self.payoff_p2)


# =============================================================================
# Pair-wise tournament
# =============================================================================


def run_pairwise_tournament(
    strategies: dict[str, Any],
    *,
    n_episodes_per_pair: int = 10,
    episode_steps: int = 50,
    play_match_fn: Any | None = None,
) -> TournamentResult:
    """
    Run a round-robin pair-wise tournament.

    `strategies` is dict[name, strategy_obj]. Each strategy must provide:
        - .reset(): reset internal state
        - .act_as_rl_action(book, inventory, step) -> action in [-1, 1]^4
          (or accept a single `step` argument, for simple baselines)

    `play_match_fn(strat_i, strat_j) -> (r_i, r_j)`:
        If None, falls back to a default synthetic simulator (no Rust gateway,
        pure-Python embedded mini matching).

    Returns a TournamentResult.
    """
    names = list(strategies.keys())
    n = len(names)
    payoff_p1 = np.zeros((n, n))
    payoff_p2 = np.zeros((n, n))
    raw: dict[tuple[str, str], list[tuple[float, float]]] = {}

    pm = play_match_fn or _default_synthetic_match

    for i, ni in enumerate(names):
        for j, nj in enumerate(names):
            results = []
            for _ in range(n_episodes_per_pair):
                r1, r2 = pm(strategies[ni], strategies[nj])
                results.append((r1, r2))
            payoff_p1[i, j] = float(np.mean([r[0] for r in results]))
            payoff_p2[i, j] = float(np.mean([r[1] for r in results]))
            raw[(ni, nj)] = results

    return TournamentResult(
        strategy_names=names,
        payoff_p1=payoff_p1,
        payoff_p2=payoff_p2,
        raw_rewards=raw,
    )


# =============================================================================
# Default synthetic match
# -----------------------------------------------------------------------------
# A pure-Python mid-price GBM + simple fill model, no Rust gateway required.
# Provided as a fallback so tournament tests can run anywhere.
# =============================================================================


def _default_synthetic_match(
    strat_a: Any, strat_b: Any, steps: int = 50, seed: int | None = None
) -> tuple[float, float]:
    """
    Minimal synthetic match between strat_a and strat_b.

    Model:
    - mid = GBM with sigma=0.001 per step
    - Both sides post quotes; if a quote crosses the opponent's quote, it
      trades with size = min(my_size, their_size).
    - reward = realized PnL - inventory penalty

    Returns (reward_a, reward_b).
    """
    rng = np.random.default_rng(seed)
    mid = 100.0
    inv_a, inv_b = 0.0, 0.0
    pnl_a, pnl_b = 0.0, 0.0

    # Reset strategy state
    if hasattr(strat_a, "reset"):
        strat_a.reset()
    if hasattr(strat_b, "reset"):
        strat_b.reset()

    for t in range(steps):
        # Build a fake BookSnapshot (single level at mid +/- spread)
        from ai.rl_env.client import BookSnapshot, Level
        spread_raw = 100000  # 0.001 absolute
        mid_raw = int(mid * 1e8)
        book = BookSnapshot(
            symbol="SYN-BTC",
            bids=(Level(mid_raw - spread_raw // 2, 1_00000000),),
            asks=(Level(mid_raw + spread_raw // 2, 1_00000000),),
        )

        # Get actions
        try:
            if hasattr(strat_a, "act_as_rl_action"):
                # Baseline interface; signature may vary.
                try:
                    act_a = strat_a.act_as_rl_action(book, inv_a, t)
                except TypeError:
                    act_a = strat_a.act_as_rl_action(t)
            else:
                act_a = np.zeros(4)
        except Exception:
            act_a = np.zeros(4)

        try:
            if hasattr(strat_b, "act_as_rl_action"):
                try:
                    act_b = strat_b.act_as_rl_action(book, inv_b, t)
                except TypeError:
                    act_b = strat_b.act_as_rl_action(t)
            else:
                act_b = np.zeros(4)
        except Exception:
            act_b = np.zeros(4)

        # Simplified fill: if a posts buy size_frac > 0 and b posts sell
        # size_frac > 0, each fills min(size) at mid.
        a_buy_size = max(0.0, float(act_a[2]))
        a_sell_size = max(0.0, float(act_a[3]))
        b_buy_size = max(0.0, float(act_b[2]))
        b_sell_size = max(0.0, float(act_b[3]))

        # a buys from b
        x = min(a_buy_size, b_sell_size)
        if x > 0:
            inv_a += x
            inv_b -= x
            # Fill at mid; PnL is captured at mark-to-market.
        # b buys from a
        y = min(b_buy_size, a_sell_size)
        if y > 0:
            inv_a -= y
            inv_b += y

        # mid GBM step
        z = rng.standard_normal()
        mid *= np.exp(0.001 * z - 0.5 * 1e-6)

        # Mark-to-market PnL delta (terminal-only in this simplified model)
        pnl_a += inv_a * (mid - 100.0) * 0
        pnl_b += inv_b * (mid - 100.0) * 0

    # Terminal: value the remaining inventory at the final mid minus a penalty.
    INVENTORY_PENALTY = 0.5
    final_pnl_a = inv_a * (mid - 100.0) - INVENTORY_PENALTY * inv_a**2
    final_pnl_b = inv_b * (mid - 100.0) - INVENTORY_PENALTY * inv_b**2

    return float(final_pnl_a), float(final_pnl_b)
