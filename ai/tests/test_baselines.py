"""tests/test_baselines.py - Unit tests for financial baseline strategies."""

from __future__ import annotations

import numpy as np

from ai.baselines.avellaneda_stoikov import AvellanedaStoikovAgent, AvellanedaStoikovConfig
from ai.baselines.twap import TWAPAgent, TWAPConfig
from ai.baselines.vwap import VWAPAgent, VWAPConfig
from ai.rl_env.client import BookSnapshot, Level


def _book(mid_raw: int, spread_raw: int = 100000) -> BookSnapshot:
    return BookSnapshot(
        symbol="BTC-USD",
        bids=(Level(price_raw=mid_raw - spread_raw // 2, qty_raw=1_00000000),),
        asks=(Level(price_raw=mid_raw + spread_raw // 2, qty_raw=1_00000000),),
    )


# =============================================================================
# AS tests
# =============================================================================


def test_as_action_shape_and_range() -> None:
    agent = AvellanedaStoikovAgent()
    agent.reset()
    book = _book(50_000_00000000)
    action = agent.act_as_rl_action(book, inventory=0.0, step=0)
    assert action.shape == (4,)
    assert -1.0 <= action[0] <= 1.0
    assert -1.0 <= action[1] <= 1.0
    assert 0.0 <= action[2] <= 1.0
    assert 0.0 <= action[3] <= 1.0


def test_as_skews_quote_with_inventory() -> None:
    """Long inventory (+5) shifts reservation price down; ask should move toward mid."""
    cfg = AvellanedaStoikovConfig(gamma=0.5, k=1.5)
    agent = AvellanedaStoikovAgent(cfg)
    agent.reset()
    book = _book(50_000_00000000)

    # Step enough times to build mid history (so vol is non-zero).
    for _ in range(20):
        agent.act(book, inventory=0.0, step=0)

    # inventory = 0: bid_off ~= ask_off
    bid0, ask0, _, _ = agent.act(book, inventory=0.0, step=10)

    # inventory = +5: agent wants to sell -> ask_off should shrink.
    bid_pos, ask_pos, _, _ = agent.act(book, inventory=5.0, step=10)

    # Implementation: bid_off = half - r_off_bps; r_off_bps is negative when long
    #   -> bid_off > half_spread, ask_off < half_spread.
    assert ask_pos < ask0 + 1e-3  # ask closer to mid
    assert bid_pos >= bid0 - 1e-3  # bid further from mid


def test_as_empty_book_returns_zero() -> None:
    agent = AvellanedaStoikovAgent()
    empty = BookSnapshot(symbol="X", bids=(), asks=())
    bid, ask, bs, as_ = agent.act(empty, 0.0, 0)
    assert (bid, ask, bs, as_) == (0.0, 0.0, 0.0, 0.0)


# =============================================================================
# TWAP tests
# =============================================================================


def test_twap_uniform_qty() -> None:
    cfg = TWAPConfig(total_qty=1.0, total_steps=10)
    agent = TWAPAgent(cfg)
    agent.reset()
    qtys = []
    for t in range(10):
        a = agent.act_as_rl_action(t)
        # buy side: size_frac sits at index 2 (frac x max_size_units_env = qty).
        qtys.append(a[2] * cfg.max_size_units_env)
    total = sum(qtys)
    assert abs(total - cfg.total_qty) < 1e-6


def test_twap_zero_after_exhausted() -> None:
    cfg = TWAPConfig(total_qty=0.5, total_steps=5)
    agent = TWAPAgent(cfg)
    agent.reset()
    for t in range(5):
        agent.act_as_rl_action(t)
    a_extra = agent.act_as_rl_action(5)
    # Budget exhausted; size_frac should be 0.
    assert a_extra[2] == 0.0


# =============================================================================
# VWAP tests
# =============================================================================


def test_vwap_u_shape() -> None:
    """VWAP profile should be U-shaped: open and close exceed the middle."""
    cfg = VWAPConfig(total_qty=1.0, total_steps=10, u_shape_strength=2.0)
    agent = VWAPAgent(cfg)
    profile = agent._profile
    assert profile[0] > profile[5]
    assert profile[-1] > profile[5]
    assert abs(profile.sum() - 1.0) < 1e-6


def test_vwap_sums_to_target() -> None:
    # total_qty must keep every per-step target <= max_size_units_env, otherwise
    # the extreme-volume bins get clipped at size_frac=1. A mild U-shape and
    # small total_qty avoids that.
    cfg = VWAPConfig(total_qty=0.5, total_steps=20, u_shape_strength=1.0)
    agent = VWAPAgent(cfg)
    agent.reset()
    total = 0.0
    for t in range(20):
        a = agent.act_as_rl_action(t)
        total += a[2] * cfg.max_size_units_env
    assert abs(total - cfg.total_qty) < 1e-3
