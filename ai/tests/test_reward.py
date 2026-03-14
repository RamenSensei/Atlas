"""tests/test_reward.py - Reward-function unit tests."""

from __future__ import annotations

from ai.rl_env.client import BookSnapshot, Level
from ai.rl_env.reward import FillSummary, RewardConfig, compute_reward


def _book() -> BookSnapshot:
    return BookSnapshot(
        symbol="BTC-USD",
        bids=(Level(price_raw=10_000_00000000, qty_raw=1),),
        asks=(Level(price_raw=10_000_50000000, qty_raw=1),),
    )


def test_baseline_no_inventory_no_fills() -> None:
    cfg = RewardConfig()
    r, b = compute_reward(
        pnl_delta=0.0,
        inventory=0.0,
        fills=None,
        book=_book(),
        prev_high_watermark=0.0,
        current_pnl=0.0,
        cfg=cfg,
    )
    assert abs(r) < 1e-9
    assert b["pnl_delta"] == 0.0


def test_inventory_penalty_grows_quadratically() -> None:
    cfg = RewardConfig(lambda_inventory=1.0)
    _, b1 = compute_reward(
        pnl_delta=0.0, inventory=1.0, fills=None, book=_book(),
        prev_high_watermark=0.0, current_pnl=0.0, cfg=cfg,
    )
    _, b2 = compute_reward(
        pnl_delta=0.0, inventory=2.0, fills=None, book=_book(),
        prev_high_watermark=0.0, current_pnl=0.0, cfg=cfg,
    )
    # Quadratic: penalty at 2.0 is 4x penalty at 1.0.
    assert abs(b2["inventory_penalty"] / b1["inventory_penalty"] - 4.0) < 1e-6


def test_drawdown_penalty() -> None:
    cfg = RewardConfig(lambda_drawdown=1.0)
    r, b = compute_reward(
        pnl_delta=0.0, inventory=0.0, fills=None, book=_book(),
        prev_high_watermark=10.0,    # peak = 10
        current_pnl=7.0,             # now 7 -> drawdown = 3
        cfg=cfg,
    )
    assert abs(b["drawdown"] - (-3.0)) < 1e-6


def test_risk_breach_hardwall() -> None:
    cfg = RewardConfig(lambda_risk_breach=100.0, inventory_limit=5.0)
    _, b = compute_reward(
        pnl_delta=0.0, inventory=10.0, fills=None, book=_book(),
        prev_high_watermark=0.0, current_pnl=0.0, cfg=cfg,
    )
    # 10 - 5 = 5 over limit; penalty = 100 x 5 = 500.
    assert abs(b["risk_breach"] - (-500.0)) < 1e-6


def test_adverse_selection_taker_buy_above_mid() -> None:
    """Taker buy above mid -> we lost -> adverse cost > 0."""
    cfg = RewardConfig(lambda_adverse_select=1.0, lambda_tcost=0.0)
    book = _book()
    mid = (book.bids[0].price_raw + book.asks[0].price_raw) / 2 / 1e8
    # taker buy at mid + 10.
    fill = FillSummary(price=mid + 10.0, qty=1.0, taker_side="buy", is_taker=True)
    _, b = compute_reward(
        pnl_delta=0.0, inventory=0.0, fills=[fill], book=book,
        prev_high_watermark=0.0, current_pnl=0.0, cfg=cfg,
    )
    # adverse_selection should be -10 * 1 * 1.0 (deviation * qty * lambda).
    assert b["adverse_selection"] < 0
