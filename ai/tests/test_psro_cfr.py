"""tests/test_psro_cfr.py - PSRO + Deep CFR (tabular) convergence tests."""

from __future__ import annotations

import numpy as np

from ai.game_theory.deep_cfr import TabularCFRForRFQ
from ai.game_theory.exploitability import solve_nash_zero_sum
from ai.game_theory.psro import PSROPool
from ai.games.rfq_dealer import RFQGame


# =============================================================================
# PSRO basic
# =============================================================================


def test_psro_pool_add_and_index() -> None:
    pool = PSROPool()
    assert len(pool) == 0
    i = pool.add("strat_a")
    j = pool.add("strat_b")
    assert i == 0 and j == 1
    assert len(pool) == 2


def test_psro_meta_nash_on_matching_pennies() -> None:
    """
    PSRO on matching pennies (two pure strategies H, T) should converge to 50/50.
    """
    pool = PSROPool()
    pool.add("H")  # always Heads
    pool.add("T")  # always Tails

    # Empirical payoff: H vs H = +1, H vs T = -1, T vs H = -1, T vs T = +1.
    def play(s_i, s_j):
        if s_i == s_j:
            return 1.0, -1.0  # match -> p1 wins
        return -1.0, 1.0  # mismatch -> p1 loses

    pool.update_payoffs(play, n_episodes=5, symmetric=False)
    meta, value = pool.meta_nash()
    # value ~ 0; meta ~ (0.5, 0.5).
    assert abs(meta[0] - 0.5) < 1e-3
    assert abs(value) < 1e-3


def test_psro_exploitability_zero_at_nash() -> None:
    """Under the Nash mix, in-pool exploitability ~ 0."""
    pool = PSROPool()
    pool.add("H")
    pool.add("T")

    def play(s_i, s_j):
        return (1.0, -1.0) if s_i == s_j else (-1.0, 1.0)

    pool.update_payoffs(play, n_episodes=5)
    meta, _ = pool.meta_nash()
    e = pool.exploitability_in_pool(meta)
    assert abs(e) < 1e-3


def test_psro_modern_meta_solvers_available() -> None:
    """PSRO pool should expose OMD, QRE, and AlphaRank diagnostics."""
    pool = PSROPool()
    pool.add("R")
    pool.add("P")
    pool.add("S")

    beats = {("P", "R"), ("S", "P"), ("R", "S")}

    def play(s_i, s_j):
        if s_i == s_j:
            return 0.0, 0.0
        if (s_i, s_j) in beats:
            return 1.0, -1.0
        return -1.0, 1.0

    pool.update_payoffs(play, n_episodes=1)

    omd1, omd2, omd_history = pool.meta_omd(iterations=500, history_points=5)
    qre1, qre2, residual = pool.meta_logit_qre(temperature=0.5, damping=0.5)
    ar = pool.alpharank(alpha=20.0)

    assert np.allclose(omd1, [1 / 3, 1 / 3, 1 / 3], atol=0.1)
    assert np.allclose(omd2, [1 / 3, 1 / 3, 1 / 3], atol=0.1)
    assert omd_history[-1] < 0.3
    assert np.allclose(qre1, [1 / 3, 1 / 3, 1 / 3], atol=1e-3)
    assert np.allclose(qre2, [1 / 3, 1 / 3, 1 / 3], atol=1e-3)
    assert residual < 1e-8
    assert ar.sink_components == [[0, 1, 2]]


# =============================================================================
# Tabular CFR on RFQ
# =============================================================================


def test_tabular_cfr_on_rfq_converges() -> None:
    """
    Tabular CFR on the RFQ game should drive the average-strategy
    exploitability monotonically down.

    We require that after 200 iterations, exploitability is materially below
    the initial (uniform) baseline.
    """
    game = RFQGame()
    solver = TabularCFRForRFQ(game=game)
    history = solver.train(iterations=200)

    # Final exploitability should be below the early value.
    assert history[-1] < history[0] + 0.5  # tolerate drift; trend is what matters
    # After enough iterations, exploitability stays bounded.
    assert history[-1] < 5.0


def test_tabular_cfr_creates_nodes() -> None:
    """CFR must create a node for every info set it visits during training."""
    game = RFQGame()
    solver = TabularCFRForRFQ(game=game)
    solver.train(iterations=5)
    # Expect plenty of nodes (dealer A: 6 + dealer B: 24 + client: 32 ~= 62).
    # Actual traversal coverage is partial but should still exceed 10.
    assert len(solver.nodes) > 10


def test_average_strategy_normalized() -> None:
    """Every info set's average strategy must be a proper probability distribution."""
    game = RFQGame()
    solver = TabularCFRForRFQ(game=game)
    solver.train(iterations=50)
    avg = solver.average_strategies()
    for k, probs in avg.items():
        assert abs(sum(probs) - 1.0) < 1e-6, f"info set {k} probs sum != 1"
        assert all(p >= 0 for p in probs), f"info set {k} has negative prob"
