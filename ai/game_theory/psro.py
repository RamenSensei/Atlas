"""
ai/game_theory/psro.py — Policy Space Response Oracles (PSRO).

Reference:
    Lanctot, M. et al. (2017). "A Unified Game-Theoretic Approach to
    Multiagent Reinforcement Learning." NeurIPS 2017.
Follow-ups:
- alpha-PSRO (Muller et al. 2020): tighter NashConv bound.
- Pipeline PSRO (McAleer et al. 2020): parallel best-response training.

Direct self-play often gets stuck in mediocre equilibria (rock-paper-scissors
cycles). PSRO maintains a population of strategies:
    1. Maintain a population Pi = {pi_1, pi_2, ..., pi_k}.
    2. Compute the empirical payoff matrix over Pi.
    3. Solve the meta-game Nash to get meta-strategy sigma (a distribution over Pi).
    4. Train a new strategy pi_{k+1} = best response to sigma.
    5. Add to the population and iterate.

This recipe has been used in OpenAI Five, DeepMind AlphaStar, and Pluribus
(no-limit poker).

Math:
    Let BR(sigma) be a best response to an opponent mixture sigma:
        BR(sigma) = argmax_pi U(pi, sigma)
    PSRO converges iff:
        U(BR(sigma_k), sigma_k) -> U(sigma_k, sigma_k)   (NashConv -> 0)

This module provides:
- PSROPool: strategy population + empirical payoff matrix.
- meta_nash: LP-based Nash for the zero-sum meta-game.
- step(): add a best response and update.

"Policy" is any callable that can interact with the simulator. Training a
best response via RL requires torch; that is left as a stub and lives in
training/ scripts.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

import numpy as np

from ai.game_theory.exploitability import (
    exploitability_matrix_game,
    solve_nash_zero_sum,
)
from ai.game_theory.payoff_matrix import EmpiricalPayoff, PayoffMatrix


# =============================================================================
# PSROPool
# =============================================================================


@dataclass
class PSROPool:
    """
    PSRO strategy pool + empirical payoff matrix.

    Usage:
        pool = PSROPool()
        pool.add(initial_policy_1)
        pool.add(initial_policy_2)

        for iter in range(N):
            pool.update_payoffs(play_match_fn, n_episodes=30)
            meta = pool.meta_nash()
            br = train_best_response(pool, meta)  # via RL or hand-crafted
            pool.add(br)
            conv = pool.exploitability_estimate(meta)
            print(f"iter {iter}: pool_size={len(pool)} exploit={conv:.3f}")
    """

    policies: list[Any] = field(default_factory=list)
    # Last payoff matrix produced by update_payoffs.
    _payoff_p1: np.ndarray | None = field(default=None, init=False, repr=False)
    _payoff_p2: np.ndarray | None = field(default=None, init=False, repr=False)
    # Tracks which (i,j) pairs have been evaluated (for incremental builds).
    _empirical: EmpiricalPayoff | None = field(default=None, init=False, repr=False)

    def __len__(self) -> int:
        return len(self.policies)

    def add(self, policy: Any) -> int:
        """Add a new policy to the pool. Returns its index."""
        self.policies.append(policy)
        # Adding a strategy invalidates the cached matrix; rebuild on next update.
        self._empirical = None
        self._payoff_p1 = None
        self._payoff_p2 = None
        return len(self.policies) - 1

    # -------------------------------------------------------------------------
    # Payoff collection
    # -------------------------------------------------------------------------

    def update_payoffs(
        self,
        play_match: Callable[[Any, Any], tuple[float, float]],
        n_episodes: int = 30,
        symmetric: bool = False,
    ) -> PayoffMatrix:
        """
        Run n_episodes for each pair (pi_i, pi_j) and (re)build the payoff matrix.

        Returns: the updated PayoffMatrix.
        """
        ep = EmpiricalPayoff(strategies=self.policies, n_episodes_per_pair=n_episodes)
        ep.collect(play_match, n_episodes, symmetric=symmetric)
        mat = ep.to_matrix()
        self._empirical = ep
        self._payoff_p1 = mat.p1_payoffs
        self._payoff_p2 = mat.p2_payoffs
        return mat

    # -------------------------------------------------------------------------
    # Meta-Nash: solve Nash on the empirical matrix
    # -------------------------------------------------------------------------

    def meta_nash(self) -> tuple[np.ndarray, float]:
        """
        Solve the zero-sum Nash equilibrium on the current empirical payoff matrix.

        Returns:
            (meta_strategy, value). meta_strategy in Delta^k.
        """
        if self._payoff_p1 is None:
            raise RuntimeError("call update_payoffs first")
        # Symmetric self-play uses the p1 matrix.
        sigma1, sigma2, value = solve_nash_zero_sum(self._payoff_p1)
        # Symmetric game: meta strategy = average of both sides.
        meta = 0.5 * (sigma1 + sigma2)
        meta = meta / meta.sum()
        return meta, value

    # -------------------------------------------------------------------------
    # Exploitability estimate (within the pool, not via BR training)
    # -------------------------------------------------------------------------

    def exploitability_in_pool(self, meta: np.ndarray) -> float:
        """
        In-pool exploitability of meta.

        Note: only valid within the current pool. True exploitability requires
        training a best response. Pool-internal exploitability trending to 0
        is a reasonable PSRO progress signal.
        """
        if self._payoff_p1 is None:
            raise RuntimeError("call update_payoffs first")
        return exploitability_matrix_game(self._payoff_p1, meta, meta)

    def meta_omd(self, **kwargs) -> tuple[np.ndarray, np.ndarray, list[float]]:
        """
        Approximate the zero-sum meta-game with optimistic mirror descent.

        This is a first-order alternative to LP-based ``meta_nash`` for larger
        or frequently refreshed PSRO populations. Keyword arguments are passed
        to ``ai.game_theory.meta_solvers.OMDConfig``.
        """
        if self._payoff_p1 is None:
            raise RuntimeError("call update_payoffs first")
        from ai.game_theory.meta_solvers import OMDConfig, optimistic_mirror_descent_zero_sum

        cfg = OMDConfig(**kwargs)
        return optimistic_mirror_descent_zero_sum(self._payoff_p1, cfg)

    def meta_logit_qre(self, **kwargs) -> tuple[np.ndarray, np.ndarray, float]:
        """
        Compute a logit/quantal-response fixed point for the general-sum pool.

        This is useful when tournament payoffs are not exactly zero-sum and an
        exact Nash computation would be brittle or unnecessarily expensive.
        Keyword arguments are passed to ``LogitQREConfig``.
        """
        if self._payoff_p1 is None or self._payoff_p2 is None:
            raise RuntimeError("call update_payoffs first")
        from ai.game_theory.meta_solvers import LogitQREConfig, logit_quantal_response_equilibrium

        cfg = LogitQREConfig(**kwargs)
        return logit_quantal_response_equilibrium(
            PayoffMatrix(self._payoff_p1, self._payoff_p2),
            cfg,
        )

    def alpharank(self, **kwargs):
        """
        AlphaRank-style evolutionary ranking over the current symmetric payoff.

        Keyword arguments are passed to ``alpharank_symmetric``.
        """
        if self._payoff_p1 is None:
            raise RuntimeError("call update_payoffs first")
        from ai.game_theory.meta_solvers import alpharank_symmetric

        return alpharank_symmetric(self._payoff_p1, **kwargs)

    # -------------------------------------------------------------------------
    # Helper: sample a pure opponent from meta (e.g. for BR training)
    # -------------------------------------------------------------------------

    def sample_opponent(self, meta: np.ndarray, rng: np.random.Generator | None = None) -> Any:
        """Sample an opponent policy according to the meta distribution."""
        rng = rng or np.random.default_rng()
        idx = int(rng.choice(len(self), p=meta))
        return self.policies[idx]


# =============================================================================
# Main loop: one PSRO iteration
# =============================================================================


def psro_step(
    pool: PSROPool,
    play_match: Callable[[Any, Any], tuple[float, float]],
    train_best_response: Callable[[PSROPool, np.ndarray], Any],
    n_episodes_payoff: int = 30,
) -> tuple[np.ndarray, float, float]:
    """
    Run a single PSRO iteration:
        1. Update payoff matrix.
        2. Solve meta-Nash.
        3. Train best response and add it to the pool.
        4. Recompute exploitability (lower bound).

    Returns:
        (meta, exploitability_before, exploitability_after)
    """
    # 1) Update payoffs
    pool.update_payoffs(play_match, n_episodes=n_episodes_payoff, symmetric=True)
    meta, _ = pool.meta_nash()
    exploit_before = pool.exploitability_in_pool(meta)

    # 2) Train new BR
    new_br = train_best_response(pool, meta)
    pool.add(new_br)

    # 3) Recompute
    pool.update_payoffs(play_match, n_episodes=n_episodes_payoff, symmetric=True)
    new_meta, _ = pool.meta_nash()
    exploit_after = pool.exploitability_in_pool(new_meta)

    return new_meta, exploit_before, exploit_after
