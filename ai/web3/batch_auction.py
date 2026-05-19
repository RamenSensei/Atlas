"""
ai/web3/batch_auction.py — CoW Swap-style batch auction (anti-MEV).

Traditional AMMs settle swaps continuously, one trade at a time. Miners can
reorder transactions, enabling MEV attacks (sandwich, etc.).

CoW Swap (Gnosis, 2021+) innovations:
- Collect all buy/sell intents within a time window.
- Identify Coincidence of Wants (CoW): if A wants to buy 100 X and B wants
  to sell 100 X, match them peer-to-peer, bypassing the AMM entirely.
- Residual imbalance only is routed to the AMM.
- All trades within a batch settle at a uniform clearing price, eliminating
  sandwichable price asymmetries.

Benefits:
- Gas: amortized across many trades in one batch.
- MEV: uniform price -> no sandwich profit.
- Liquidity: matched CoWs incur no LP fee or slippage.

This is a simplified batch auction:
- Receives a list of BatchOrders.
- Computes a uniform clearing price (buy_volume == sell_volume at that price).
- Routes the residual to a fallback AMM.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Literal

from ai.web3.amm_py import ConstantProductPool


@dataclass
class BatchOrder:
    """A batch-auction order."""

    side: Literal["buy", "sell"]   # buy X with Y / sell X for Y
    amount: float                   # token X amount
    limit_price: float              # worst acceptable price (buy: max; sell: min)
    user_id: str = ""


@dataclass
class BatchOrderResult:
    """Per-order matching result."""

    order: BatchOrder
    filled_amount: float            # actual filled quantity
    fill_price: float               # actual fill price
    is_cow_match: bool              # True = matched P2P; False = routed to AMM
    settled: bool                   # whether the order was filled at all


@dataclass
class BatchAuctionResult:
    """Aggregate batch result."""

    clearing_price: float
    cow_matched_volume: float       # X volume matched P2P
    amm_residual_volume: float      # X volume routed to the AMM
    order_results: list[BatchOrderResult]
    pool_price_after: float


# =============================================================================
# BatchAuction
# =============================================================================


@dataclass
class BatchAuction:
    """
    Batch-auction matcher.

    Usage:
        ba = BatchAuction(pool)
        ba.add_order(BatchOrder("buy", 100, limit_price=101.0))
        ba.add_order(BatchOrder("sell", 80, limit_price=99.0))
        result = ba.clear()
    """

    pool: ConstantProductPool
    orders: list[BatchOrder] = field(default_factory=list)

    def add_order(self, order: BatchOrder) -> None:
        self.orders.append(order)

    def clear(self) -> BatchAuctionResult:
        """
        Match all orders. Simplified algorithm:
            1. Use the current pool price as the initial clearing price.
            2. Filter out orders violating their limit price.
            3. CoW match: pair buys with sells at the clearing price.
            4. Route residual to the AMM.
        """
        clearing_price = self.pool.price()
        # Filter orders willing to trade at clearing_price.
        valid_buys: list[BatchOrder] = []
        valid_sells: list[BatchOrder] = []
        rejected: list[BatchOrder] = []
        for o in self.orders:
            if o.side == "buy" and o.limit_price >= clearing_price:
                valid_buys.append(o)
            elif o.side == "sell" and o.limit_price <= clearing_price:
                valid_sells.append(o)
            else:
                rejected.append(o)

        # Total volumes.
        buy_volume = sum(o.amount for o in valid_buys)
        sell_volume = sum(o.amount for o in valid_sells)

        # CoW-matched volume = min(buy, sell).
        cow_volume = min(buy_volume, sell_volume)
        # Residual routed to the AMM:
        # - buy > sell: AMM buys X with leftover Y.
        # - sell > buy: AMM sells leftover X for Y.
        residual = buy_volume - sell_volume

        results: list[BatchOrderResult] = []

        # 1) Fill the CoW portion proportionally on each side.
        if cow_volume > 0 and buy_volume > 0 and sell_volume > 0:
            buy_fill_ratio = cow_volume / buy_volume
            sell_fill_ratio = cow_volume / sell_volume
            for o in valid_buys:
                cow_amt = o.amount * buy_fill_ratio
                results.append(BatchOrderResult(
                    order=o, filled_amount=cow_amt, fill_price=clearing_price,
                    is_cow_match=True, settled=True,
                ))
            for o in valid_sells:
                cow_amt = o.amount * sell_fill_ratio
                results.append(BatchOrderResult(
                    order=o, filled_amount=cow_amt, fill_price=clearing_price,
                    is_cow_match=True, settled=True,
                ))
        else:
            buy_fill_ratio = 0.0
            sell_fill_ratio = 0.0
            for o in valid_buys:
                results.append(BatchOrderResult(
                    order=o, filled_amount=0.0, fill_price=clearing_price,
                    is_cow_match=False, settled=False,
                ))
            for o in valid_sells:
                results.append(BatchOrderResult(
                    order=o, filled_amount=0.0, fill_price=clearing_price,
                    is_cow_match=False, settled=False,
                ))

        # 2) AMM residual settlement.
        amm_residual = 0.0
        if residual > 0:
            # Net buy: use Y to buy X on the AMM.
            dy_needed = residual * clearing_price * 1.01  # leave buffer
            try:
                got_x = self.pool.swap_y_to_x(dy_needed)
                amm_residual = got_x
                # Distribute proportionally across residual buy orders.
                remaining_buy = residual
                for r in results:
                    if r.order.side == "buy" and remaining_buy > 0:
                        extra = r.order.amount * (1 - buy_fill_ratio)
                        take = min(extra, remaining_buy)
                        r.filled_amount += take
                        if take > 0:
                            r.settled = True
                        remaining_buy -= take
            except ValueError:
                pass
        elif residual < 0:
            # Net sell: swap excess X into Y on the AMM.
            dx_to_sell = -residual
            try:
                got_y = self.pool.swap_x_to_y(dx_to_sell)  # noqa
                amm_residual = dx_to_sell
                remaining_sell = -residual
                for r in results:
                    if r.order.side == "sell" and remaining_sell > 0:
                        extra = r.order.amount * (1 - sell_fill_ratio)
                        take = min(extra, remaining_sell)
                        r.filled_amount += take
                        if take > 0:
                            r.settled = True
                        remaining_sell -= take
            except ValueError:
                pass

        # Rejected orders.
        for o in rejected:
            results.append(BatchOrderResult(
                order=o, filled_amount=0.0, fill_price=clearing_price,
                is_cow_match=False, settled=False,
            ))

        return BatchAuctionResult(
            clearing_price=clearing_price,
            cow_matched_volume=cow_volume,
            amm_residual_volume=amm_residual,
            order_results=results,
            pool_price_after=self.pool.price(),
        )
