"""tests/test_eval_metrics.py - Unit tests for evaluation metrics."""

from __future__ import annotations

import numpy as np

from ai.eval.metrics import (
    compute_execution_metrics,
    compute_market_making_metrics,
    sharpe_ratio,
)


def test_sharpe_zero_when_const_returns() -> None:
    """Constant returns -> std=0 -> sharpe=0."""
    rets = np.full(100, 0.01)
    assert sharpe_ratio(rets) == 0.0


def test_sharpe_positive() -> None:
    """Positive-mean returns -> sharpe > 0."""
    np.random.seed(42)
    rets = np.random.normal(0.001, 0.01, 1000)
    s = sharpe_ratio(rets, periods_per_year=252)
    assert s > 0


def test_execution_metrics_buy_above_decision() -> None:
    """Buying above the decision price -> IS > 0, slippage > 0."""
    m = compute_execution_metrics(
        decision_price=100.0,
        side="buy",
        fills=[(101.0, 0.5), (102.0, 0.5)],
        target_qty=1.0,
    )
    assert m.total_qty_filled == 1.0
    assert abs(m.avg_fill_price - 101.5) < 1e-6
    assert m.implementation_shortfall > 0  # bought high
    assert m.slippage_bps > 0
    assert m.fill_ratio == 1.0
    assert m.n_trades == 2


def test_execution_metrics_sell_below_decision_is_cost() -> None:
    m = compute_execution_metrics(
        decision_price=100.0,
        side="sell",
        fills=[(99.0, 1.0)],
        target_qty=1.0,
    )
    # Sold low: IS = (avg - decision) x side(-1) x qty = -1 x -1 x 1 = +1.
    assert m.implementation_shortfall > 0


def test_execution_metrics_partial_fill() -> None:
    m = compute_execution_metrics(
        decision_price=100.0,
        side="buy",
        fills=[(100.0, 0.3)],
        target_qty=1.0,
    )
    assert m.fill_ratio == 0.3


def test_market_making_metrics_smoke() -> None:
    """Smoke test: doesn't crash and returns the dataclass."""
    pnl = np.linspace(0, 10, 100)
    inv = np.zeros(100)
    inv[20:30] = 0.5
    prices = np.array([100.0, 101.0, 100.5])
    qtys = np.array([1.0, 1.0, 1.0])
    sides = ["buy", "sell", "buy"]
    mids = np.array([100.5, 101.2, 100.7])
    mids_after = np.array([100.4, 101.4, 100.6])

    m = compute_market_making_metrics(
        pnl_series=pnl,
        inventory_series=inv,
        fill_prices=prices,
        fill_qtys=qtys,
        fill_sides=sides,
        mid_at_fill=mids,
        mid_post_fill=mids_after,
    )
    assert m.n_fills == 3
    assert m.total_pnl == 10.0
    assert 0.0 <= m.inventory_zero_pct <= 1.0
