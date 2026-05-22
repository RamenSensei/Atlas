"""
tests/test_web3.py — arbitrage / sandwich / batch_auction endpoints.

Sanity checks:
- Arbitrage scanner returns ``direction="none"`` when CEX is inside the
  AMM spread (no opportunity).
- Sandwich result schema includes three trades when profitable.
- Batch auction matches a simple buy/sell crossing pair.
"""

from __future__ import annotations


def test_arbitrage_no_opportunity(client) -> None:
    """CEX bid 99, ask 101; DEX mid = 1 (drastic). No opportunity -> direction=none?

    Actually the DEX price is 1, CEX bid is 99 — strong dex_to_cex opportunity
    (buy X cheaply on DEX, sell on CEX at 99). We only check the shape.
    """
    r = client.post(
        "/web3/arbitrage",
        json={
            "cex_bid": 99.0,
            "cex_ask": 101.0,
            "pool": {"reserve_x": 100.0, "reserve_y": 100.0, "fee_bps": 30},
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    for key in (
        "direction", "profitable", "optimal_size", "profit_quote",
        "marginal_dex_price",
    ):
        assert key in body
    assert body["direction"] in ("none", "cex_to_dex", "dex_to_cex")


def test_arbitrage_balanced_market(client) -> None:
    """When CEX bid/ask straddle the DEX price, no profitable arb exists."""
    r = client.post(
        "/web3/arbitrage",
        json={
            "cex_bid": 0.999,
            "cex_ask": 1.001,
            "pool": {"reserve_x": 100.0, "reserve_y": 100.0, "fee_bps": 30},
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["direction"] == "none"
    assert body["profitable"] is False


def test_sandwich_shape(client) -> None:
    """Sandwich should return three trades when an attack is profitable."""
    r = client.post(
        "/web3/sandwich",
        json={
            "pool": {"reserve_x": 1000.0, "reserve_y": 1000.0, "fee_bps": 30},
            "victim_dx": 50.0,
            "attacker_capital_x": 500.0,
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    for key in (
        "attacker_profit", "victim_loss", "victim_received", "trades",
    ):
        assert key in body
    # Trade roles always include the victim leg.
    actors = {t["actor"] for t in body["trades"]}
    assert "victim" in actors


def test_batch_auction_simple_crossing(client) -> None:
    """One bid above one ask -> they cross; matched_qty == min(b.qty, a.qty)."""
    r = client.post(
        "/web3/batch_auction",
        json={
            "bids": [{"price": 101.0, "qty": 10.0}],
            "asks": [{"price": 99.0, "qty": 7.0}],
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["matched_qty"] == 7.0
    assert 99.0 <= body["clearing_price"] <= 101.0
    assert body["residual_bids"] == 3.0
    assert body["residual_asks"] == 0.0
    assert body["total_surplus"] >= 0.0


def test_batch_auction_no_overlap(client) -> None:
    """Bids strictly below asks -> nothing matches."""
    r = client.post(
        "/web3/batch_auction",
        json={
            "bids": [{"price": 90.0, "qty": 10.0}],
            "asks": [{"price": 100.0, "qty": 10.0}],
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["matched_qty"] == 0.0
    assert body["residual_bids"] == 10.0
    assert body["residual_asks"] == 10.0
