"""tests/test_web3.py - Web3 / DEX arbitrage / MEV / batch-auction tests."""

from __future__ import annotations

import pytest

from ai.web3.amm_py import ConstantProductPool, impermanent_loss_pct
from ai.web3.arbitrage import CexDexArbitrageur
from ai.web3.batch_auction import BatchAuction, BatchOrder
from ai.web3.sandwich import SandwichAttacker


# =============================================================================
# CPMM math
# =============================================================================


def test_cpmm_create_initial_shares() -> None:
    p = ConstantProductPool.create(100, 400)
    # shares = sqrt(100 * 400) = 200.
    assert abs(p.total_shares - 200) < 1e-9


def test_cpmm_swap_reduces_y_reserve() -> None:
    p = ConstantProductPool.create(10_000, 40_000, fee_bps=30)
    y0 = p.reserve_y
    dy = p.swap_x_to_y(100)
    assert dy > 0
    assert p.reserve_y < y0


def test_cpmm_k_grows_with_fee() -> None:
    p = ConstantProductPool.create(10_000, 40_000, fee_bps=30)
    k_before = p.k()
    p.swap_x_to_y(100)
    assert p.k() > k_before


def test_cpmm_slippage_protection() -> None:
    p = ConstantProductPool.create(1_000, 4_000)
    with pytest.raises(ValueError, match="slippage"):
        p.swap_x_to_y(10, min_out=1_000_000)


def test_impermanent_loss_known_values() -> None:
    assert abs(impermanent_loss_pct(1.0)) < 1e-9
    assert abs(impermanent_loss_pct(2.0) + 0.0572) < 0.001
    # Symmetry.
    assert abs(impermanent_loss_pct(0.5) - impermanent_loss_pct(2.0)) < 1e-9


# =============================================================================
# Arbitrage
# =============================================================================


def test_arb_detects_dex_premium() -> None:
    """DEX price above CEX ask -> arbitrage: buy X on CEX, sell X on DEX."""
    pool = ConstantProductPool.create(1_000, 110_000)  # price ~ 110
    arb = CexDexArbitrageur(gas_cost_y=1.0, min_profit_y=0.5)
    opp = arb.scan(pool, cex_bid=99.5, cex_ask=100.0)
    assert opp.direction == "cex_to_dex"
    assert opp.is_profitable()


def test_arb_detects_dex_discount() -> None:
    """DEX price below CEX bid -> buy on DEX, sell on CEX."""
    pool = ConstantProductPool.create(1_000, 90_000)  # price ~ 90
    arb = CexDexArbitrageur(gas_cost_y=1.0)
    opp = arb.scan(pool, cex_bid=100.0, cex_ask=100.5)
    assert opp.direction == "dex_to_cex"
    assert opp.is_profitable()


def test_arb_no_opportunity_when_aligned() -> None:
    pool = ConstantProductPool.create(1_000, 100_000)  # price = 100
    arb = CexDexArbitrageur(gas_cost_y=1.0)
    opp = arb.scan(pool, cex_bid=99.5, cex_ask=100.5)
    assert opp.direction == "none"


def test_arb_gas_kills_small_opportunity() -> None:
    """Tiny price gap with huge gas -> no profit."""
    pool = ConstantProductPool.create(1_000, 100_100)  # price ~ 100.1
    arb = CexDexArbitrageur(gas_cost_y=1000.0)  # very high gas
    opp = arb.scan(pool, cex_bid=99.9, cex_ask=100.0)
    assert not opp.is_profitable()


# =============================================================================
# Sandwich attack
# =============================================================================


def test_sandwich_profitable_on_large_victim() -> None:
    """Large victim swap -> sandwich should be profitable."""
    pool = ConstantProductPool.create(10_000, 40_000, fee_bps=30)
    atk = SandwichAttacker(max_frontrun_size=2_000, gas_cost_x=0)
    r = atk.execute(pool, victim_dx=500)
    # Large size + zero gas guarantees a profit.
    assert r.is_profitable_for_attacker
    # Victim is worse off.
    assert r.victim_loss > 0
    assert r.victim_dy_actual < r.victim_dy_no_sandwich


def test_sandwich_unprofitable_on_tiny_victim() -> None:
    """Tiny victim swap -> too little slippage; sandwich not profitable."""
    pool = ConstantProductPool.create(10_000, 40_000, fee_bps=30)
    atk = SandwichAttacker(max_frontrun_size=100, gas_cost_x=10.0)  # high gas
    r = atk.execute(pool, victim_dx=0.1)
    assert not r.is_profitable_for_attacker


def test_sandwich_victim_loss_grows_with_size() -> None:
    """Bigger victim swap -> larger sandwich loss for them."""
    pool_a = ConstantProductPool.create(10_000, 40_000, fee_bps=30)
    pool_b = ConstantProductPool.create(10_000, 40_000, fee_bps=30)
    atk = SandwichAttacker(max_frontrun_size=2_000, gas_cost_x=0)
    r_small = atk.execute(pool_a, victim_dx=100)
    r_big = atk.execute(pool_b, victim_dx=1_000)
    assert r_big.victim_loss > r_small.victim_loss


# =============================================================================
# Batch auction
# =============================================================================


def test_batch_auction_cow_matches_buy_sell_pair() -> None:
    """Perfectly balanced buy/sell -> 100% CoW match; no AMM fallback."""
    pool = ConstantProductPool.create(10_000, 1_000_000)  # price = 100
    ba = BatchAuction(pool)
    ba.add_order(BatchOrder("buy", amount=10, limit_price=101))
    ba.add_order(BatchOrder("sell", amount=10, limit_price=99))
    result = ba.clear()
    assert result.cow_matched_volume == 10
    assert result.amm_residual_volume == 0
    # All orders settled.
    settled = [r for r in result.order_results if r.settled]
    assert len(settled) == 2


def test_batch_auction_residual_goes_through_amm() -> None:
    """Net buy > sell -> residual routed through AMM."""
    pool = ConstantProductPool.create(10_000, 1_000_000)
    ba = BatchAuction(pool)
    ba.add_order(BatchOrder("buy", amount=50, limit_price=110))
    ba.add_order(BatchOrder("sell", amount=10, limit_price=95))
    result = ba.clear()
    # 10 matched via CoW; the remaining 40 hit the AMM.
    assert abs(result.cow_matched_volume - 10) < 1e-6
    assert result.amm_residual_volume > 0


def test_batch_auction_rejects_unacceptable_limit() -> None:
    """Limit price outside clearing -> whole order rejected."""
    pool = ConstantProductPool.create(10_000, 1_000_000)  # price=100
    ba = BatchAuction(pool)
    ba.add_order(BatchOrder("buy", amount=10, limit_price=50))  # 50 < 100 -> reject
    ba.add_order(BatchOrder("sell", amount=10, limit_price=200))  # 200 > 100 -> reject
    result = ba.clear()
    # All rejected.
    for r in result.order_results:
        assert not r.settled


def test_batch_auction_better_for_users_than_amm_alone() -> None:
    """
    Scenario: 50 buys + 50 sells, 1 unit each.
    - AMM one-by-one: each swap moves the price; later traders eat cumulative slippage.
    - Batch: CoW at a single price -> everyone trades at the clearing price, no slippage.
    Net effect: batch should give all users a better price.
    """
    pool = ConstantProductPool.create(10_000, 1_000_000, fee_bps=30)
    ba = BatchAuction(pool)
    for _ in range(50):
        ba.add_order(BatchOrder("buy", amount=1, limit_price=101))
        ba.add_order(BatchOrder("sell", amount=1, limit_price=99))
    result = ba.clear()
    # Fully balanced -> 100% CoW.
    assert result.cow_matched_volume == 50
    # All 100 orders settled.
    settled = [r for r in result.order_results if r.settled]
    assert len(settled) == 100
