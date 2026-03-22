"""tests/test_client_decode.py - gRPC client decode helpers (no server needed)."""

from __future__ import annotations

from ai.rl_env.client import BookSnapshot, Level, _decimal_str_to_raw


def test_decimal_str_to_raw_simple() -> None:
    assert _decimal_str_to_raw("100", 8) == 100 * 10**8
    assert _decimal_str_to_raw("100.5", 8) == 100 * 10**8 + 5 * 10**7
    assert _decimal_str_to_raw("0.00000001", 8) == 1


def test_decimal_str_to_raw_truncate_extra_digits() -> None:
    # Digits beyond scale are truncated.
    assert _decimal_str_to_raw("100.123456789", 8) == 100 * 10**8 + 12345678


def test_decimal_str_to_raw_negative() -> None:
    assert _decimal_str_to_raw("-50.5", 8) == -(50 * 10**8 + 5 * 10**7)


def test_book_snapshot_helpers() -> None:
    book = BookSnapshot(
        symbol="BTC-USD",
        bids=(Level(100_00000000, 1), Level(99_00000000, 2)),
        asks=(Level(101_00000000, 1), Level(102_00000000, 2)),
    )
    assert book.best_bid == Level(100_00000000, 1)
    assert book.best_ask == Level(101_00000000, 1)
    assert book.mid_raw == 100_50000000  # (100 + 101) / 2 x 1e8
    assert book.spread_raw == 1_00000000
    assert not book.is_crossed


def test_crossed_book() -> None:
    """bid >= ask -> crossed."""
    book = BookSnapshot(
        symbol="X",
        bids=(Level(200, 1),),
        asks=(Level(150, 1),),
    )
    assert book.is_crossed
