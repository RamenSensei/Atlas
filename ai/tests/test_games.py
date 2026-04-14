"""tests/test_games.py - Toy-game tests."""

from __future__ import annotations

import numpy as np

from ai.games.cournot import cournot_nash_q_continuous, cournot_payoff_matrix
from ai.games.rfq_dealer import (
    ClientChoice,
    Inventory,
    Quote,
    RFQGame,
    RFQState,
    Side,
    compute_payoffs,
)


# =============================================================================
# Cournot
# =============================================================================


def test_cournot_matrix_shape() -> None:
    M = cournot_payoff_matrix(max_q=5)
    assert M.shape == (6, 6)


def test_cournot_q_zero_zero_profit() -> None:
    """Both produce 0 -> profit 0."""
    M = cournot_payoff_matrix()
    assert M[0, 0] == 0


def test_cournot_continuous_nash() -> None:
    """a=10, b=1, c=1 -> q* = (10-1)/3 = 3."""
    assert abs(cournot_nash_q_continuous(10, 1, 1) - 3.0) < 1e-9


def test_cournot_matrix_nash_close_to_continuous() -> None:
    """The discretized matrix Nash should sit near the continuous solution q=3."""
    M = cournot_payoff_matrix(a=10, b=1, c=1, max_q=10)
    # At (q1=q2=3), no unilateral deviation is strictly better (max-min row view).
    best_against_3 = int(np.argmax(M[:, 3]))
    assert best_against_3 == 3  # When the other side plays q=3, I also pick q=3.


# =============================================================================
# RFQ game
# =============================================================================


def test_rfq_chance_outcomes_count() -> None:
    g = RFQGame()
    outcomes = list(g.all_chance_outcomes())
    assert len(outcomes) == 18  # 2 sides x 3 inv x 3 inv
    # Probabilities sum to 1.
    total = sum(p for _, _, _, p in outcomes)
    assert abs(total - 1.0) < 1e-9


def test_rfq_compute_payoffs_refuse_zero() -> None:
    """All refuse -> three-way zero payoff."""
    s = RFQState(
        side=Side.BUY, inv_a=Inventory.FLAT, inv_b=Inventory.FLAT,
        quote_a=Quote.REFUSE, quote_b=Quote.REFUSE,
        client_choice=ClientChoice.REFUSE,
    )
    a, b, c = compute_payoffs(s)
    assert (a, b, c) == (0.0, 0.0, 0.0)


def test_rfq_compute_payoffs_dealer_a_with_long_inventory_sells_to_buy_client() -> None:
    """
    Client BUY, Dealer A LONG, TIGHT quote, client picks A:
    Dealer A pockets spread + inv bonus (LONG selling to BUY client -> +3).
    """
    s = RFQState(
        side=Side.BUY, inv_a=Inventory.LONG, inv_b=Inventory.FLAT,
        quote_a=Quote.TIGHT, quote_b=Quote.WIDE,
        client_choice=ClientChoice.A,
    )
    a, b, c = compute_payoffs(s)
    # spread TIGHT = 1.0, bonus = +3 -> a = 4.0.
    assert abs(a - 4.0) < 1e-6
    assert b == 0.0
    assert abs(c + 1.0) < 1e-6   # client paid the spread


def test_rfq_uniform_strategy_baseline() -> None:
    """
    Under uniform strategies, all three expected payoffs compute cleanly
    (no exceptions, finite values).
    """
    g = RFQGame()
    n_act = 4
    n_cli = 3
    strat_a = {}
    strat_b = {}
    strat_c = {}
    a, b, c = g.evaluate(strat_a, strat_b, strat_c)
    assert np.isfinite(a) and np.isfinite(b) and np.isfinite(c)


def test_rfq_pure_strategy_difference() -> None:
    """
    Dealer A always TIGHT vs always REFUSE: clear gap, because under REFUSE
    the client never picks A -> A's payoff = 0.
    """
    g = RFQGame()
    n_dealer = 4
    n_cli = 3

    # Dealer A always TIGHT.
    pure_tight_a = [0.0] * n_dealer
    pure_tight_a[Quote.TIGHT] = 1.0
    strat_a_tight = {}
    for side in (Side.BUY, Side.SELL):
        for ia in Inventory:
            strat_a_tight[("A", int(side), int(ia))] = pure_tight_a

    # Dealer A always REFUSE.
    pure_refuse_a = [0.0] * n_dealer
    pure_refuse_a[Quote.REFUSE] = 1.0
    strat_a_refuse = {}
    for side in (Side.BUY, Side.SELL):
        for ia in Inventory:
            strat_a_refuse[("A", int(side), int(ia))] = pure_refuse_a

    # Uniform for B and C.
    a_tight_val, _, _ = g.evaluate(strat_a_tight, {}, {})
    a_refuse_val, _, _ = g.evaluate(strat_a_refuse, {}, {})

    # Dealer A always TIGHT must beat always REFUSE.
    assert a_tight_val > a_refuse_val
