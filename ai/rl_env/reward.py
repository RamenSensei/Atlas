"""Multi-objective reward for market-making / execution RL.

A pure PnL reward causes well-known pathologies: the agent accumulates
inventory (tail-risk blowup), trades aggressively into spreads
(transaction cost drag) and exposes itself to adverse selection. We
therefore use a weighted sum with the structure motivated by
Avellaneda & Stoikov (2008), Buehler et al. (2018/2024) and standard
industry practice::

    reward_t = pnl_delta_t
             - lambda_inv  * inventory_t^2          # quadratic inventory penalty
             - lambda_adv  * adverse_selection_t    # toxic-flow penalty
             - lambda_tc   * transaction_cost_t     # taker fee + crossing cost
             - lambda_dd   * drawdown_t             # equity drawdown
             - lambda_risk * max(0, |inv| - cap)    # inventory hard wall

CARA utility (``U(W) = -exp(-gamma W) / gamma``) is numerically unstable
for large PnL and is therefore reserved for episode-end terms in
Buehler-style frameworks. The step-wise reward uses the linear-penalty
formulation above for stability.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

from ai.rl_env.client import BookSnapshot


# =============================================================================
# RewardConfig
# =============================================================================


@dataclass
class RewardConfig:
    """Coefficients for each reward component."""

    # Quadratic inventory penalty (matches gamma in AS notation).
    lambda_inventory: float = 0.01
    # Per-unit penalty for adverse-selection (fill price drifts against us).
    lambda_adverse_select: float = 0.5
    # Penalty for taker trades (proportional to spread).
    lambda_tcost: float = 1.0
    # Penalty applied to running drawdown vs high-watermark.
    lambda_drawdown: float = 0.1
    # Hard-wall penalty once inventory exceeds the cap.
    lambda_risk_breach: float = 10.0
    inventory_limit: float = 10.0
    # Penalty at terminal step if inventory is not flat.
    terminal_inventory_penalty: float = 0.1


# =============================================================================
# Reward step
# =============================================================================


def compute_reward(
    *,
    pnl_delta: float,
    inventory: float,
    fills: list["FillSummary"] | None = None,
    book: BookSnapshot,
    prev_high_watermark: float,
    current_pnl: float,
    cfg: RewardConfig = RewardConfig(),
    is_terminal: bool = False,
) -> tuple[float, dict[str, float]]:
    """Compute one-step reward plus a per-component breakdown.

    The breakdown dict is intended for logging / dashboards and contains
    the signed contribution of each term to the total reward.
    """
    breakdown: dict[str, float] = {"pnl_delta": pnl_delta}

    # 1) Quadratic inventory penalty.
    inv_penalty = cfg.lambda_inventory * (inventory**2)
    breakdown["inventory_penalty"] = -inv_penalty

    # 2) Adverse selection: how far the fill price drifted against us.
    adv_cost = 0.0
    if fills:
        mid_raw = book.mid_raw
        if mid_raw is not None:
            mid = mid_raw / 1e8
            for f in fills:
                # Taker buy paying above mid (or taker sell paying below)
                # is an unfavourable execution for the agent.
                deviation = (f.price - mid) * (1 if f.taker_side == "buy" else -1)
                adv_cost += max(0.0, deviation) * f.qty
    adv_penalty = cfg.lambda_adverse_select * adv_cost
    breakdown["adverse_selection"] = -adv_penalty

    # 3) Transaction cost: charge taker fills the current spread.
    tc = 0.0
    if fills and book.spread_raw:
        spread = book.spread_raw / 1e8
        for f in fills:
            if f.is_taker:
                tc += spread * f.qty
    tcost_penalty = cfg.lambda_tcost * tc
    breakdown["tcost"] = -tcost_penalty

    # 4) Drawdown from the running high-watermark.
    dd = max(0.0, prev_high_watermark - current_pnl)
    dd_penalty = cfg.lambda_drawdown * dd
    breakdown["drawdown"] = -dd_penalty

    # 5) Inventory hard wall.
    breach = max(0.0, abs(inventory) - cfg.inventory_limit)
    breach_penalty = cfg.lambda_risk_breach * breach
    breakdown["risk_breach"] = -breach_penalty

    # 6) Terminal inventory penalty.
    terminal_pen = 0.0
    if is_terminal and abs(inventory) > 1e-6 and book.mid_raw is not None:
        mid = book.mid_raw / 1e8
        terminal_pen = cfg.terminal_inventory_penalty * abs(inventory) * mid
        breakdown["terminal_inventory"] = -terminal_pen

    reward = (
        pnl_delta
        - inv_penalty
        - adv_penalty
        - tcost_penalty
        - dd_penalty
        - breach_penalty
        - terminal_pen
    )
    breakdown["total"] = reward
    return reward, breakdown


# =============================================================================
# FillSummary
# =============================================================================


@dataclass
class FillSummary:
    """Minimal fill description passed from the env to the reward."""

    price: float
    qty: float
    taker_side: str  # "buy" or "sell"
    is_taker: bool   # True if the agent's order was the taker side
