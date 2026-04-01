"""
ai/game_theory/regret_matching.py — Hart & Mas-Colell (2000) regret matching.

Reference:
    Hart, S. & Mas-Colell, A. (2000). "A Simple Adaptive Procedure Leading to
    Correlated Equilibrium." Econometrica 68(5): 1127-1150.

Regret matching is the core subroutine of CFR (Zinkevich 2007); Deep CFR
(Brown 2019) extends it to NNs.

Math:
    Single player against a fixed opponent distribution. At each round t the
    player picks action a_t in A:
        1. Counterfactual regret:
               R_t(a) = u_t(a) - u_t(a_t)
        2. Cumulative regret:
               R_bar_T(a) = sum_t R_t(a)
        3. Next-round strategy = positive regret normalized:
               p_{T+1}(a) = max(0, R_bar_T(a)) / sum_a' max(0, R_bar_T(a'))
               (uniform if all regrets are nonpositive)

Convergence:
- Hart-Mas-Colell: average strategy -> correlated equilibrium.
- In two-player zero-sum games, the average strategy converges to a Nash
  equilibrium at rate O(1/sqrt(T)) (improvable to O(1/T) with CFR+).

Provided here:
- RegretMatcher: single-player regret matching.
- regret_matching_loop: two-player matrix-game self-play to validate other
  solvers (PSRO, Deep CFR) converge to the same equilibrium.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np


# =============================================================================
# RegretMatcher
# =============================================================================


@dataclass
class RegretMatcher:
    """
    Single-player regret matching.

    Usage:
        rm = RegretMatcher(n_actions=3)
        for t in range(T):
            strategy = rm.current_strategy()
            a = sample from strategy
            opponent_a = ...
            utilities = utility_vector_given_opponent(opponent_a)  # (n_actions,)
            rm.observe(utilities, played_action=a)
        avg_strategy = rm.average_strategy()
    """

    n_actions: int
    cumulative_regret: np.ndarray = field(init=False)
    cumulative_strategy: np.ndarray = field(init=False)
    iterations: int = field(default=0, init=False)

    def __post_init__(self) -> None:
        self.cumulative_regret = np.zeros(self.n_actions)
        self.cumulative_strategy = np.zeros(self.n_actions)

    # -------------------------------------------------------------------------
    # Current strategy (derived from positive regret)
    # -------------------------------------------------------------------------

    def current_strategy(self) -> np.ndarray:
        """
        p(a) = max(0, R_bar(a)) / sum max(0, R_bar(a)).
        Uniform if all regrets are nonpositive.
        """
        positive = np.maximum(0.0, self.cumulative_regret)
        s = positive.sum()
        if s > 1e-12:
            return positive / s
        return np.full(self.n_actions, 1.0 / self.n_actions)

    def average_strategy(self) -> np.ndarray:
        """Time-average mixed strategy (theoretically converges to Nash)."""
        s = self.cumulative_strategy.sum()
        if s > 1e-12:
            return self.cumulative_strategy / s
        return np.full(self.n_actions, 1.0 / self.n_actions)

    # -------------------------------------------------------------------------
    # Update
    # -------------------------------------------------------------------------

    def observe(self, utilities: np.ndarray, played_action: int) -> None:
        """
        utilities: (n_actions,) - "what reward I would have received" for each action.
        played_action: the action actually taken.

        Updates cumulative regret and cumulative strategy (for time averaging).
        """
        if utilities.shape != (self.n_actions,):
            raise ValueError(f"utilities shape mismatch: {utilities.shape}")
        played_util = utilities[played_action]
        regrets = utilities - played_util
        self.cumulative_regret += regrets
        # Track current strategy for the time average.
        self.cumulative_strategy += self.current_strategy()
        self.iterations += 1


# =============================================================================
# Two-player matrix game regret-matching loop
# =============================================================================


def regret_matching_loop(
    payoff_p1: np.ndarray,
    iterations: int = 10_000,
    seed: int = 42,
) -> tuple[np.ndarray, np.ndarray, list[float]]:
    """
    Two-player zero-sum matrix game self-play with regret matching.

    payoff_p1: (n, m) player-1 payoff matrix (p2 = -p1).

    Returns:
        avg_strategy_p1: (n,)
        avg_strategy_p2: (m,)
        nash_conv_history: list[float] - NashConv every ~iterations/100 steps.

    NashConv (zero-sum):
        NashConv(sigma) = max_x v(x, sigma_2) - min_y v(sigma_1, y)
                        = sum of both players' best-response gaps
    Zero at a Nash equilibrium.
    """
    rng = np.random.default_rng(seed)
    n, m = payoff_p1.shape

    rm_p1 = RegretMatcher(n)
    rm_p2 = RegretMatcher(m)
    history: list[float] = []

    for t in range(iterations):
        # 1) Sample actions
        s1 = rm_p1.current_strategy()
        s2 = rm_p2.current_strategy()
        a1 = int(rng.choice(n, p=s1))
        a2 = int(rng.choice(m, p=s2))

        # 2) Counterfactual utility vectors ("had I played a instead")
        # Player 1: utility vector against p2's actual action a2
        u1 = payoff_p1[:, a2]
        # Player 2: utility vector against p1's actual action a1
        # p2 payoff is -payoff_p1[a1, :] (zero-sum)
        u2 = -payoff_p1[a1, :]

        rm_p1.observe(u1, a1)
        rm_p2.observe(u2, a2)

        if (t + 1) % max(iterations // 100, 1) == 0:
            avg1 = rm_p1.average_strategy()
            avg2 = rm_p2.average_strategy()
            nc = nash_conv_zero_sum(payoff_p1, avg1, avg2)
            history.append(nc)

    return rm_p1.average_strategy(), rm_p2.average_strategy(), history


# =============================================================================
# NashConv: distance from Nash
# =============================================================================


def nash_conv_zero_sum(
    payoff_p1: np.ndarray, sigma1: np.ndarray, sigma2: np.ndarray
) -> float:
    """
    NashConv for zero-sum games:
        [max_x x^T A sigma2 - sigma1^T A sigma2]   (p1 deviation gain)
      + [sigma1^T A sigma2 - min_y sigma1^T A y]   (p2 deviation gain)
      = max_x (A sigma2)_x - min_y (sigma1 A)_y
    """
    p1_best = float(np.max(payoff_p1 @ sigma2))
    p2_best = float(np.min(sigma1 @ payoff_p1))  # min because p2 = -p1
    current_p1 = float(sigma1 @ payoff_p1 @ sigma2)
    # gap1 = p1_best - current_p1 ; gap2 = current_p1 - p2_best
    return (p1_best - current_p1) + (current_p1 - p2_best)
