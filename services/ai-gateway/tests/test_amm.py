"""
tests/test_amm.py — V2/V3 swap + IL endpoints.

Numeric sanity:
- V2 swap should reduce reserve_y (selling X for Y) and conserve k near-exactly
  (fee imposes a slight increase: k_after >= k_before).
- V3 swap on a wide range should produce strictly positive output, no ticks
  crossed.
- IL: at price_t1 == price_t0, IL is exactly 0 and LP value == HODL value.
"""

from __future__ import annotations

import math


def test_v2_swap_x_for_y_decreases_y(client) -> None:
    """Swapping X in should reduce reserve_y and bump reserve_x."""
    r = client.post(
        "/amm/v2/swap",
        json={
            "reserve_x": 100.0,
            "reserve_y": 100.0,
            "fee_bps": 30,
            "amount_in": 10.0,
            "side": "x_for_y",
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    for key in (
        "amount_out", "new_reserve_x", "new_reserve_y",
        "price_impact_bps", "effective_price", "mid_before",
        "mid_after", "k_before", "k_after",
    ):
        assert key in body, f"missing key {key} in {body}"

    assert body["new_reserve_x"] > 100.0
    assert body["new_reserve_y"] < 100.0
    assert body["amount_out"] > 0.0
    # Fees mean k grows slightly.
    assert body["k_after"] >= body["k_before"] - 1e-6


def test_v2_swap_y_for_x_decreases_x(client) -> None:
    """Mirror direction: swapping Y for X should reduce reserve_x."""
    r = client.post(
        "/amm/v2/swap",
        json={
            "reserve_x": 100.0,
            "reserve_y": 200.0,
            "fee_bps": 30,
            "amount_in": 20.0,
            "side": "y_for_x",
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["new_reserve_x"] < 100.0
    assert body["new_reserve_y"] > 200.0


def test_v2_swap_zero_amount_rejected(client) -> None:
    """``amount_in <= 0`` -> 400."""
    r = client.post(
        "/amm/v2/swap",
        json={
            "reserve_x": 100.0,
            "reserve_y": 100.0,
            "fee_bps": 30,
            "amount_in": 0.0,
            "side": "x_for_y",
        },
    )
    assert r.status_code == 400


def test_v3_swap_in_range(client) -> None:
    """V3 swap on a wide range should produce a positive output, 0 ticks crossed."""
    r = client.post(
        "/amm/v3/swap",
        json={
            "sqrt_p_x96": 1.0,
            "liquidity": 1_000_000.0,
            "tick_current": 0,
            "tick_lower": -10_000,
            "tick_upper": 10_000,
            "fee_bps": 30,
            "amount_in": 100.0,
            "side": "x_for_y",
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["amount_out"] > 0.0
    assert body["ticks_crossed"] == 0
    assert body["new_sqrt_p_x96"] < 1.0  # x_for_y pushes price down


def test_v3_swap_runs_out_of_range(client) -> None:
    """Huge swap on a narrow position pegs the price and reports 1 tick crossed."""
    r = client.post(
        "/amm/v3/swap",
        json={
            "sqrt_p_x96": 1.0,
            "liquidity": 100.0,
            "tick_current": 0,
            "tick_lower": -10,
            "tick_upper": 10,
            "fee_bps": 30,
            "amount_in": 10_000.0,
            "side": "x_for_y",
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["ticks_crossed"] == 1


def test_lp_il_zero_at_equal_prices(client) -> None:
    """If price_t1 == price_t0, IL is exactly 0 and value_lp == value_hodl."""
    r = client.post("/amm/lp/il", json={"price_t0": 100.0, "price_t1": 100.0})
    assert r.status_code == 200, r.text
    body = r.json()
    assert math.isclose(body["il_pct"], 0.0, abs_tol=1e-12)
    assert math.isclose(body["value_lp_quote"], body["value_hodl_quote"], rel_tol=1e-9)


def test_lp_il_negative_for_price_move(client) -> None:
    """A 4x price move triggers ~5.7% IL (textbook number)."""
    r = client.post("/amm/lp/il", json={"price_t0": 100.0, "price_t1": 400.0})
    assert r.status_code == 200, r.text
    body = r.json()
    # Expected: 2*sqrt(4)/(1+4) - 1 = 4/5 - 1 = -0.2.
    assert math.isclose(body["il_pct"], -0.2, abs_tol=1e-9)
    assert body["value_lp_quote"] < body["value_hodl_quote"]
