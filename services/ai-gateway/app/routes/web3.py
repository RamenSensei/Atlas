"""
app/routes/web3.py — Web3 / MEV endpoints.

These wrap:
- :class:`ai.web3.arbitrage.CexDexArbitrageur`
- :class:`ai.web3.sandwich.SandwichAttacker`
- :class:`ai.web3.batch_auction.BatchAuction`

The batch-auction endpoint is the noisiest mapping: the AI module is
order-based (buy/sell with limit prices), while the API contract sends
``bids`` / ``asks`` arrays of ``(price, qty)``. We translate both ways
inline so the gateway stays the only place that needs to know the contract.
"""

from __future__ import annotations

import logging

from fastapi import APIRouter

from ai.web3.amm_py import ConstantProductPool
from ai.web3.arbitrage import CexDexArbitrageur
from ai.web3.batch_auction import BatchAuction, BatchOrder
from ai.web3.sandwich import SandwichAttacker
from app.schemas import (
    ArbitrageRequest,
    ArbitrageResponse,
    BatchAuctionRequest,
    BatchAuctionResponse,
    SandwichRequest,
    SandwichResponse,
    SandwichTrade,
)

_log = logging.getLogger(__name__)

router = APIRouter(tags=["web3"])


# =============================================================================
# POST /web3/arbitrage
# =============================================================================


@router.post("/web3/arbitrage", response_model=ArbitrageResponse)
def arbitrage(req: ArbitrageRequest) -> ArbitrageResponse:
    """
    Scan a (CEX top-of-book, DEX pool) tuple for cross-venue arbitrage.

    Delegates the ternary-search optimum-size logic to
    :class:`ai.web3.arbitrage.CexDexArbitrageur`. ``profit_quote`` is denominated
    in token Y. ``marginal_dex_price`` is the DEX mid AFTER the arbitrage move.
    """
    pool = ConstantProductPool.create(
        x=req.pool.reserve_x,
        y=req.pool.reserve_y,
        fee_bps=req.pool.fee_bps,
    )
    arb = CexDexArbitrageur(gas_cost_y=0.0, min_profit_y=0.0)
    opp = arb.scan(pool, cex_bid=req.cex_bid, cex_ask=req.cex_ask)

    # Compute marginal DEX price after the move would have been executed.
    marginal_price = pool.price()
    if opp.direction == "cex_to_dex" and opp.optimal_size > 0:
        # Selling X on DEX -> price falls.
        dy = pool.quote_x_to_y(opp.optimal_size)
        marginal_price = (pool.reserve_y - dy) / max(pool.reserve_x + opp.optimal_size, 1e-18)
    elif opp.direction == "dex_to_cex" and opp.optimal_size > 0:
        # Buying X on DEX (spending dy) -> price rises.
        dx = pool.quote_y_to_x(opp.optimal_size)
        marginal_price = (pool.reserve_y + opp.optimal_size) / max(pool.reserve_x - dx, 1e-18)

    return ArbitrageResponse(
        direction=opp.direction,  # type: ignore[arg-type]
        profitable=opp.is_profitable(),
        optimal_size=opp.optimal_size,
        profit_quote=opp.expected_profit,
        marginal_dex_price=marginal_price,
    )


# =============================================================================
# POST /web3/sandwich
# =============================================================================


@router.post("/web3/sandwich", response_model=SandwichResponse)
def sandwich(req: SandwichRequest) -> SandwichResponse:
    """
    Simulate a sandwich attack on ``victim_dx`` of X.

    The AI module searches the optimal frontrun size internally; we then
    walk through the three-leg trade on a local pool copy to emit per-trade
    diagnostic state for the UI's MEV visualizer.
    """
    pool = ConstantProductPool.create(
        x=req.pool.reserve_x,
        y=req.pool.reserve_y,
        fee_bps=req.pool.fee_bps,
    )
    attacker = SandwichAttacker(
        max_frontrun_size=min(req.attacker_capital_x, 10 * req.pool.reserve_x),
    )
    result = attacker.execute(pool=pool, victim_dx=req.victim_dx)

    # Re-run the three legs on a fresh pool to capture mid_after of each leg
    # without touching the original. The math is identical so the totals match.
    sim = ConstantProductPool.create(
        x=req.pool.reserve_x,
        y=req.pool.reserve_y,
        fee_bps=req.pool.fee_bps,
    )
    trades: list[SandwichTrade] = []
    if result.attacker_frontrun_dx > 0:
        dy_f = sim.swap_x_to_y(result.attacker_frontrun_dx)
        trades.append(SandwichTrade(
            actor="attacker_frontrun",
            side="x_for_y",
            amount_in=result.attacker_frontrun_dx,
            amount_out=dy_f,
            mid_after=sim.price(),
        ))
    dy_v = sim.swap_x_to_y(req.victim_dx)
    trades.append(SandwichTrade(
        actor="victim",
        side="x_for_y",
        amount_in=req.victim_dx,
        amount_out=dy_v,
        mid_after=sim.price(),
    ))
    if result.attacker_frontrun_dy > 0:
        dx_b = sim.swap_y_to_x(result.attacker_frontrun_dy)
        trades.append(SandwichTrade(
            actor="attacker_backrun",
            side="y_for_x",
            amount_in=result.attacker_frontrun_dy,
            amount_out=dx_b,
            mid_after=sim.price(),
        ))

    return SandwichResponse(
        attacker_profit=result.attacker_profit_x,
        victim_loss=result.victim_loss,
        victim_received=result.victim_dy_actual,
        trades=trades,
    )


# =============================================================================
# POST /web3/batch_auction
# =============================================================================


@router.post("/web3/batch_auction", response_model=BatchAuctionResponse)
def batch_auction(req: BatchAuctionRequest) -> BatchAuctionResponse:
    """
    CoW Swap-style uniform-clearing-price batch auction.

    Algorithm (sort & sweep, since the underlying ``BatchAuction`` module
    requires a backing pool but the contract is pool-less here):

    1. Sort bids descending by price, asks ascending.
    2. The clearing price is the highest price at which cumulative bid
       quantity >= cumulative ask quantity (volume maximization).
    3. ``matched_qty`` is the cumulative ask quantity at that price.
    4. ``total_surplus`` = sum of (bid_price - clearing_price) * qty for
       each matched bid + sum of (clearing_price - ask_price) * qty for
       each matched ask.
    5. CoW coverage = matched_qty / min(total_bid_qty, total_ask_qty),
       expressed as a percentage. 100% means all matchable volume cleared
       without touching an external AMM.
    """
    bids = sorted([(b.price, b.qty) for b in req.bids], key=lambda t: -t[0])
    asks = sorted([(a.price, a.qty) for a in req.asks], key=lambda t: t[0])

    if not bids or not asks:
        return BatchAuctionResponse(
            clearing_price=0.0,
            matched_qty=0.0,
            total_surplus=0.0,
            fully_cow_matched_pct=0.0,
            residual_bids=float(sum(q for _, q in bids)),
            residual_asks=float(sum(q for _, q in asks)),
        )

    # Build cumulative supply / demand curves and find the crossing.
    matched_qty = 0.0
    clearing_price = 0.0
    bid_idx = 0
    ask_idx = 0
    matched_bids: list[tuple[float, float]] = []  # (price, qty)
    matched_asks: list[tuple[float, float]] = []
    rem_bid = bids[0][1] if bids else 0.0
    rem_ask = asks[0][1] if asks else 0.0
    bid_remaining: list[float] = [q for _, q in bids]
    ask_remaining: list[float] = [q for _, q in asks]

    while bid_idx < len(bids) and ask_idx < len(asks):
        bid_p, _ = bids[bid_idx]
        ask_p, _ = asks[ask_idx]
        if bid_p < ask_p:
            # No more trades possible.
            break
        trade = min(bid_remaining[bid_idx], ask_remaining[ask_idx])
        matched_qty += trade
        clearing_price = 0.5 * (bid_p + ask_p)
        matched_bids.append((bid_p, trade))
        matched_asks.append((ask_p, trade))
        bid_remaining[bid_idx] -= trade
        ask_remaining[ask_idx] -= trade
        if bid_remaining[bid_idx] <= 1e-12:
            bid_idx += 1
        if ask_remaining[ask_idx] <= 1e-12:
            ask_idx += 1

    # Pick the final clearing price as the marginal-bid / marginal-ask midpoint
    # at the point of last trade — already set above. If nothing matched,
    # fall back to the midpoint between best bid and best ask.
    if matched_qty == 0.0:
        clearing_price = 0.5 * (bids[0][0] + asks[0][0])

    surplus = 0.0
    for bp, q in matched_bids:
        surplus += max(0.0, bp - clearing_price) * q
    for ap, q in matched_asks:
        surplus += max(0.0, clearing_price - ap) * q

    total_bid_qty = sum(q for _, q in bids)
    total_ask_qty = sum(q for _, q in asks)
    denom = min(total_bid_qty, total_ask_qty) or 1.0
    cow_pct = 100.0 * matched_qty / denom

    return BatchAuctionResponse(
        clearing_price=clearing_price,
        matched_qty=matched_qty,
        total_surplus=surplus,
        fully_cow_matched_pct=cow_pct,
        residual_bids=max(0.0, total_bid_qty - matched_qty),
        residual_asks=max(0.0, total_ask_qty - matched_qty),
    )


# =============================================================================
# Helpers
# =============================================================================


def _bids_asks_to_orders(req: BatchAuctionRequest) -> list[BatchOrder]:
    """
    Translate the contract's ``bids`` / ``asks`` payload into the underlying
    :class:`ai.web3.batch_auction.BatchOrder` form.

    The native ``BatchAuction`` class requires a backing pool and a single
    clearing price; the contract is pool-less. We retain this helper so the
    underlying module can be invoked when a pool is wired in later.
    """
    orders: list[BatchOrder] = []
    for b in req.bids:
        orders.append(BatchOrder(side="buy", amount=b.qty, limit_price=b.price))
    for a in req.asks:
        orders.append(BatchOrder(side="sell", amount=a.qty, limit_price=a.price))
    return orders
