"""
ai/game_theory/payoff_matrix.py — Empirical payoff matrices.

Core data structure for empirical game-theoretic research:
    A in R^{n_strategies x n_strategies}    (two-player zero-sum)
    A[i, j] = E[player 1 reward | player 1 plays i, player 2 plays j]

Each entry is the average reward over N trajectories of strategy_i vs
strategy_j.

This is the foundation of PSRO (Lanctot et al. 2017) and NFSP (Heinrich &
Silver 2015): any empirical multi-agent study starts by constructing this
matrix.

Both zero-sum (only A needed) and general-sum (A and B) games are supported.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np


# =============================================================================
# PayoffMatrix - full two-matrix representation
# =============================================================================


@dataclass
class PayoffMatrix:
    """
    Payoff matrix pair for a general-sum two-player game.

    p1_payoffs[i, j] = expected reward for player 1 (p1 plays i, p2 plays j)
    p2_payoffs[i, j] = expected reward for player 2

    Zero-sum: p2 = -p1.
    """

    p1_payoffs: np.ndarray  # (n_strats, n_strats)
    p2_payoffs: np.ndarray

    @classmethod
    def zero_sum(cls, p1: np.ndarray) -> "PayoffMatrix":
        """Zero-sum: p2 = -p1."""
        return cls(p1_payoffs=p1, p2_payoffs=-p1)

    def n_strategies(self) -> int:
        return self.p1_payoffs.shape[0]

    def expected_p1(self, p1_mixed: np.ndarray, p2_mixed: np.ndarray) -> float:
        """Player 1's expected reward under mixed strategies."""
        return float(p1_mixed @ self.p1_payoffs @ p2_mixed)

    def best_response_p1(self, p2_mixed: np.ndarray) -> int:
        """Player 1's pure best response given player 2's mixed strategy."""
        expected = self.p1_payoffs @ p2_mixed
        return int(np.argmax(expected))

    def best_response_p2(self, p1_mixed: np.ndarray) -> int:
        """Player 2's pure best response given player 1's mixed strategy."""
        expected = p1_mixed @ self.p2_payoffs
        return int(np.argmax(expected))


# =============================================================================
# EmpiricalPayoff - built via simulation
# =============================================================================


@dataclass
class EmpiricalPayoff:
    """
    Build an empirical payoff matrix by repeatedly playing the game.

    Usage:
        ep = EmpiricalPayoff(strategies=[twap, vwap, as_agent])
        ep.collect(simulator, n_episodes_per_pair=50)
        matrix = ep.to_matrix()
    """

    strategies: list  # list of policy objects (interface decided by caller)
    n_episodes_per_pair: int = 30
    # For reproducibility: per-pair (p1_reward, p2_reward) running sums.
    _sums_p1: np.ndarray = field(init=False)
    _sums_p2: np.ndarray = field(init=False)
    _counts: np.ndarray = field(init=False)

    def __post_init__(self) -> None:
        n = len(self.strategies)
        self._sums_p1 = np.zeros((n, n))
        self._sums_p2 = np.zeros((n, n))
        self._counts = np.zeros((n, n), dtype=int)

    def record(self, i: int, j: int, p1_reward: float, p2_reward: float) -> None:
        """Record one episode result for pair (i, j)."""
        self._sums_p1[i, j] += p1_reward
        self._sums_p2[i, j] += p2_reward
        self._counts[i, j] += 1

    def collect(
        self,
        play_match: Callable[[object, object], tuple[float, float]],
        n_episodes_per_pair: int | None = None,
        symmetric: bool = False,
    ) -> None:
        """
        Fill the matrix by calling play_match(strat_i, strat_j) N times for
        each pair (i, j).

        symmetric=True exploits symmetry and only runs the upper triangle,
        saving ~50% of compute. play_match returns (p1_reward, p2_reward).
        """
        n = len(self.strategies)
        N = n_episodes_per_pair or self.n_episodes_per_pair
        for i in range(n):
            for j in range(n):
                if symmetric and j < i:
                    # Already filled via symmetry
                    continue
                for _ in range(N):
                    r1, r2 = play_match(self.strategies[i], self.strategies[j])
                    self.record(i, j, r1, r2)
                    if symmetric and i != j:
                        # Swap roles to fill (j, i)
                        self.record(j, i, r2, r1)

    def to_matrix(self) -> PayoffMatrix:
        """Average the running sums into a PayoffMatrix."""
        # Avoid divide-by-zero
        counts = np.where(self._counts > 0, self._counts, 1)
        p1 = self._sums_p1 / counts
        p2 = self._sums_p2 / counts
        return PayoffMatrix(p1_payoffs=p1, p2_payoffs=p2)

    @property
    def standard_errors(self) -> np.ndarray:
        """
        Rough SE = std / sqrt(N). Only the mean is tracked here; a real SE
        would need running variance. Provided as a reminder that empirical
        estimates are noisy.
        """
        return 1.0 / np.sqrt(np.maximum(self._counts, 1))
