"""
ai/games/cournot.py — Cournot duopoly (classic Nash convergence benchmark).

In Cournot (1838), two firms simultaneously choose quantities q1, q2.
Price is set by total supply:
    p(Q) = max(0, a - b * Q),  Q = q1 + q2
Profit:
    pi_i = (p - c) * q_i,  where c is the marginal cost.

Unique symmetric Nash equilibrium:
    q* = (a - c) / (3b)
    pi_i* = (a - c)^2 / (9b)

Used as a RM / PSRO validation harness:
- Discretize q in {0, 1, ..., max_q} to obtain a finite matrix game.
- The matrix-game Nash should be close to the continuous Cournot equilibrium
  for sufficiently fine discretization.
- Verifies that our RM/PSRO solvers converge to the correct answer.

Math (symmetric Cournot):
    pi_1(q1, q2) = q1 * max(0, a - b(q1+q2) - c)
    pi_2 = symmetric
"""

from __future__ import annotations

import numpy as np


def cournot_payoff_matrix(
    a: float = 10.0,
    b: float = 1.0,
    c: float = 1.0,
    max_q: int = 10,
) -> np.ndarray:
    """
    Build a discretized Cournot payoff matrix (player-1 perspective).

    actions = {0, 1, 2, ..., max_q}
    payoff[i, j] = profit when p1 produces i and p2 produces j.

    Note: this is general-sum (not zero-sum), but RM still finds a correlated
    equilibrium in general-sum games.
    """
    n = max_q + 1
    M = np.zeros((n, n))
    for i in range(n):
        for j in range(n):
            Q = i + j
            price = max(0.0, a - b * Q)
            M[i, j] = i * (price - c)
    return M


def cournot_nash_q_continuous(a: float = 10.0, b: float = 1.0, c: float = 1.0) -> float:
    """Continuous Cournot symmetric Nash q*."""
    return (a - c) / (3 * b)
