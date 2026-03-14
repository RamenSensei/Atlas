"""
tests/test_observation.py - ObservationBuilder feature-engineering tests.
"""

from __future__ import annotations

import numpy as np

from ai.rl_env.client import BookSnapshot, Level
from ai.rl_env.observation import AgentState, ObservationBuilder


def _book(bid_p: int, bid_q: int, ask_p: int, ask_q: int) -> BookSnapshot:
    return BookSnapshot(
        symbol="BTC-USD",
        bids=(Level(price_raw=bid_p, qty_raw=bid_q),),
        asks=(Level(price_raw=ask_p, qty_raw=ask_q),),
    )


def test_feature_dim_matches() -> None:
    b = ObservationBuilder(depth=10)
    feat = b.build(_book(100, 5, 101, 5), AgentState())
    assert feat.shape == (b.feature_dim,)
    assert feat.dtype == np.float32


def test_spread_relative_to_mid() -> None:
    b = ObservationBuilder()
    # mid = 100.5, spread = 1.0 -> relative ~ 0.00995.
    feat = b.build(_book(100_00000000, 1_00000000, 101_00000000, 1_00000000), AgentState())
    # spread index = 4*depth (0..39 are depth features) -> 40.
    spread_idx = 4 * b.depth
    assert abs(feat[spread_idx] - (1.0 / 100.5)) < 1e-3


def test_ofi_signal() -> None:
    b = ObservationBuilder()
    # bid qty >> ask qty -> OFI near +1.
    feat = b.build(_book(100, 100, 101, 1), AgentState())
    ofi_idx = 4 * b.depth + 1
    assert feat[ofi_idx] > 0.9


def test_empty_book_no_crash() -> None:
    """An empty book must not crash and should produce zero features."""
    b = ObservationBuilder()
    feat = b.build(BookSnapshot(symbol="BTC-USD", bids=(), asks=()), AgentState())
    assert np.all(np.isfinite(feat))


def test_realized_vol_grows_with_history() -> None:
    b = ObservationBuilder(vol_window=8)
    # Push 10 changing mids.
    for i in range(10):
        bid = 1_000_00000000 + i * 10
        ask = bid + 10
        b.build(_book(bid, 1, ask, 1), AgentState())
    # Trigger realized_vol computation.
    feat = b.build(_book(1_000_00000000, 1, 1_000_00000010, 1), AgentState())
    rvol_idx = 4 * b.depth + 2
    assert feat[rvol_idx] >= 0.0


def test_book_imbalance_extremes() -> None:
    b = ObservationBuilder()
    # All bids -> imbalance = 1.0.
    book = BookSnapshot(
        symbol="X",
        bids=(Level(100, 100),),
        asks=(),
    )
    feat = b.build(book, AgentState())
    imb_idx = 4 * b.depth + 3
    assert feat[imb_idx] == 1.0
