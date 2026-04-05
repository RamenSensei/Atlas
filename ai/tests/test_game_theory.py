"""tests/test_game_theory.py - Game-theory module tests."""

from __future__ import annotations

import numpy as np
import pytest

from ai.game_theory.exploitability import (
    best_response_value_p1,
    best_response_value_p2,
    exploitability_matrix_game,
    solve_nash_zero_sum,
)
from ai.game_theory.payoff_matrix import EmpiricalPayoff, PayoffMatrix
from ai.game_theory.regret_matching import (
    RegretMatcher,
    nash_conv_zero_sum,
    regret_matching_loop,
)


# =============================================================================
# PayoffMatrix tests
# =============================================================================


def test_payoff_matrix_zero_sum_construction() -> None:
    p1 = np.array([[1.0, -1.0], [-1.0, 1.0]])
    m = PayoffMatrix.zero_sum(p1)
    assert m.n_strategies() == 2
    assert np.allclose(m.p1_payoffs + m.p2_payoffs, 0)


def test_payoff_matrix_expected_value_pure_strategies() -> None:
    p1 = np.array([[3.0, 0.0], [5.0, 1.0]])  # prisoner's-dilemma-ish
    m = PayoffMatrix(p1, -p1)
    # Pure strategy (0, 0) -> 3.
    sigma1 = np.array([1.0, 0.0])
    sigma2 = np.array([1.0, 0.0])
    assert abs(m.expected_p1(sigma1, sigma2) - 3.0) < 1e-9


def test_best_response_p1_to_uniform_p2() -> None:
    p1 = np.array([[10.0, 0.0], [5.0, 5.0]])
    m = PayoffMatrix(p1, -p1)
    # Against uniform p2 (0.5, 0.5), p1 expected payoff:
    #   action 0: 10x0.5 + 0x0.5 = 5
    #   action 1: 5x0.5 + 5x0.5 = 5  -> tied
    # argmax breaks ties at index 0.
    br = m.best_response_p1(np.array([0.5, 0.5]))
    assert br in (0, 1)


# =============================================================================
# EmpiricalPayoff tests
# =============================================================================


def test_empirical_payoff_collect_and_average() -> None:
    """Use a deterministic match function to verify averaging."""
    strategies = ["A", "B"]
    ep = EmpiricalPayoff(strategies=strategies, n_episodes_per_pair=10)

    def fixed_match(s_i, s_j):
        # A vs A -> (1, 1); A vs B -> (0, 2); B vs A -> (2, 0); B vs B -> (0, 0).
        if s_i == "A" and s_j == "A":
            return 1.0, 1.0
        if s_i == "A" and s_j == "B":
            return 0.0, 2.0
        if s_i == "B" and s_j == "A":
            return 2.0, 0.0
        return 0.0, 0.0

    ep.collect(fixed_match, n_episodes_per_pair=5)
    m = ep.to_matrix()
    assert abs(m.p1_payoffs[0, 0] - 1.0) < 1e-9
    assert abs(m.p1_payoffs[0, 1] - 0.0) < 1e-9
    assert abs(m.p1_payoffs[1, 0] - 2.0) < 1e-9
    assert abs(m.p2_payoffs[0, 1] - 2.0) < 1e-9


# =============================================================================
# RegretMatcher tests
# =============================================================================


def test_regret_matcher_uniform_init() -> None:
    rm = RegretMatcher(n_actions=4)
    s = rm.current_strategy()
    assert np.allclose(s, np.full(4, 0.25))


def test_regret_matcher_converges_on_simple() -> None:
    """
    Fixed opponent, utility vector [3, 1, 2] (pure best = action 0).

    Always argmax-ing the current strategy makes regret for the played action
    accumulate to 0 while others stay negative, falling back to uniform - that
    is RM by design. Sampling from the current strategy (the canonical RM
    usage) is needed to observe convergence.
    """
    rng = np.random.default_rng(0)
    rm = RegretMatcher(n_actions=3)
    utilities = np.array([3.0, 1.0, 2.0])
    for _ in range(2000):
        s = rm.current_strategy()
        action = int(rng.choice(3, p=s))
        rm.observe(utilities, played_action=action)
    avg = rm.average_strategy()
    assert avg[0] > avg[1]
    assert avg[0] > avg[2]
    # Uniform would be 33%; action 0 must dominate.
    assert avg[0] > 0.5


# =============================================================================
# Matching pennies (classic zero-sum): RM + LP both find Nash (0.5, 0.5).
# =============================================================================


def test_matching_pennies_lp_nash() -> None:
    """Matching pennies: p1 wins on (H,H) or (T,T).
    payoff_p1 = [[+1, -1], [-1, +1]]. Nash = (0.5, 0.5) for both, v = 0.
    """
    p1 = np.array([[+1.0, -1.0], [-1.0, +1.0]])
    sigma1, sigma2, v = solve_nash_zero_sum(p1)
    assert abs(sigma1[0] - 0.5) < 1e-3
    assert abs(sigma2[0] - 0.5) < 1e-3
    assert abs(v) < 1e-3


def test_matching_pennies_regret_matching_converges() -> None:
    p1 = np.array([[+1.0, -1.0], [-1.0, +1.0]])
    avg1, avg2, history = regret_matching_loop(p1, iterations=5000, seed=0)
    # Roughly (0.5, 0.5) with loose tolerance.
    assert abs(avg1[0] - 0.5) < 0.1
    assert abs(avg2[0] - 0.5) < 0.1
    # NashConv should fall and stay small.
    assert history[-1] < 0.1


def test_exploitability_matching_pennies_nash_is_zero() -> None:
    p1 = np.array([[+1.0, -1.0], [-1.0, +1.0]])
    sigma = np.array([0.5, 0.5])
    exploit = exploitability_matrix_game(p1, sigma, sigma)
    assert abs(exploit) < 1e-6


def test_exploitability_pure_strategy_in_matching_pennies() -> None:
    """A pure (1,0) strategy is easily exploited."""
    p1 = np.array([[+1.0, -1.0], [-1.0, +1.0]])
    pure = np.array([1.0, 0.0])
    exploit = exploitability_matrix_game(p1, pure, pure)
    assert exploit > 0.5


# =============================================================================
# Rock-Paper-Scissors
# =============================================================================


def test_rps_nash_uniform() -> None:
    """RPS Nash: (1/3, 1/3, 1/3)."""
    # rows: rock/paper/scissors; cols same.
    # win = +1, lose = -1, tie = 0.
    p1 = np.array([
        [0.0, -1.0, 1.0],
        [1.0, 0.0, -1.0],
        [-1.0, 1.0, 0.0],
    ])
    sigma1, sigma2, v = solve_nash_zero_sum(p1)
    assert np.allclose(sigma1, 1/3, atol=1e-3)
    assert np.allclose(sigma2, 1/3, atol=1e-3)
    assert abs(v) < 1e-3
