"""
ai/web3/arbitrage.py — CEX vs DEX arbitrage agent.

Arbitrage logic:
- CEX best_ask = X (buy one BTC there)
- DEX (AMM) current price = Y (swap one BTC for Y units of USD)
- If Y > X + gas_cost: buy on CEX, sell on DEX, profit on the spread.

Forward (CEX -> DEX): dex_price > cex_ask
Reverse (DEX -> CEX): dex_price < cex_bid

The agent must:
1. Compute net profit (subtract gas + slippage + fee + spread).
2. Choose size (too small and gas dominates; too large and slippage exceeds profit).
3. Choose direction.

Optimal trade-size math:
    For a CPMM, given cex_bid/ask and DEX state (x, y), if we swap dx of X
    out to sell on CEX:
        dy_from_dex = y * dx * (1-f) / (x + dx * (1-f))   (Y received from DEX)
        after_cex_buy = (dy_from_dex - gas) / cex_ask     (X bought back on CEX)
        profit = after_cex_buy - dx

    Optimal dx satisfies d(profit)/d(dx) = 0; closed-form or numeric search.
    This implementation uses ternary search for clarity.
"""

from __future__ import annotations

from dataclasses import dataclass

from ai.web3.amm_py import ConstantProductPool


@dataclass
class ArbitrageOpportunity:
    """A detected arbitrage opportunity."""

    direction: str  # "cex_to_dex" | "dex_to_cex"
    optimal_size: float
    expected_profit: float
    expected_gas_cost: float
    dex_price: float
    cex_bid: float
    cex_ask: float

    def is_profitable(self) -> bool:
        return self.expected_profit > 0


@dataclass
class CexDexArbitrageur:
    """
    Cross-venue arbitrage agent.

    Usage:
        arb = CexDexArbitrageur(gas_cost_y=5.0, min_profit_y=1.0)
        opp = arb.scan(pool, cex_bid=100.0, cex_ask=100.5)
        if opp.is_profitable():
            # Execute (place orders via the Rust gateway, etc.)
            pass
    """

    # Gas cost per swap, denominated in token Y.
    gas_cost_y: float = 5.0
    # Minimum acceptable net profit.
    min_profit_y: float = 1.0
    # Upper bound for the size search (guards against running out of liquidity).
    max_search_size_x: float = 100.0
    # Search precision (ternary-search iterations).
    search_iterations: int = 20

    def scan(
        self,
        pool: ConstantProductPool,
        cex_bid: float,
        cex_ask: float,
    ) -> ArbitrageOpportunity:
        """
        Scan both directions and return the better one
        (direction='none' if neither is profitable).
        """
        dex_price = pool.price()
        best = ArbitrageOpportunity(
            direction="none",
            optimal_size=0.0,
            expected_profit=0.0,
            expected_gas_cost=self.gas_cost_y,
            dex_price=dex_price,
            cex_bid=cex_bid,
            cex_ask=cex_ask,
        )

        # Case 1: DEX price > CEX ask -> buy X on CEX, sell X on DEX.
        if dex_price > cex_ask:
            size, profit = self._search_dex_sell(pool, cex_ask)
            if profit > best.expected_profit:
                best = ArbitrageOpportunity(
                    direction="cex_to_dex",  # CEX buy + DEX sell
                    optimal_size=size,
                    expected_profit=profit,
                    expected_gas_cost=self.gas_cost_y,
                    dex_price=dex_price,
                    cex_bid=cex_bid,
                    cex_ask=cex_ask,
                )

        # Case 2: DEX price < CEX bid -> buy X on DEX, sell X on CEX.
        if dex_price < cex_bid:
            size, profit = self._search_dex_buy(pool, cex_bid)
            if profit > best.expected_profit:
                best = ArbitrageOpportunity(
                    direction="dex_to_cex",
                    optimal_size=size,
                    expected_profit=profit,
                    expected_gas_cost=self.gas_cost_y,
                    dex_price=dex_price,
                    cex_bid=cex_bid,
                    cex_ask=cex_ask,
                )
        return best

    # -------------------------------------------------------------------------
    # Internal: optimal-size search
    # -------------------------------------------------------------------------

    def _search_dex_sell(
        self, pool: ConstantProductPool, cex_ask: float
    ) -> tuple[float, float]:
        """
        Sell X on DEX for Y, then buy X back on CEX @ cex_ask:
            profit(dx) = (dy(dx) - gas) / cex_ask - dx
        Maximize via ternary search.
        """
        def profit_for(dx: float) -> float:
            if dx <= 0:
                return -float("inf")
            dy = pool.quote_x_to_y(dx)
            after_buyback = (dy - self.gas_cost_y) / cex_ask
            return after_buyback - dx

        return self._binary_search_max(
            profit_for, 1e-6, self.max_search_size_x, self.search_iterations
        )

    def _search_dex_buy(
        self, pool: ConstantProductPool, cex_bid: float
    ) -> tuple[float, float]:
        """
        Buy X on DEX (spend dy), then sell X on CEX @ cex_bid:
            profit(dy) = dx_from_dex * cex_bid - dy - gas
        """
        def profit_for(dy: float) -> float:
            if dy <= 0:
                return -float("inf")
            dx = pool.quote_y_to_x(dy)
            sell_revenue = dx * cex_bid
            return sell_revenue - dy - self.gas_cost_y

        # Size is in dy units.
        return self._binary_search_max(
            profit_for, 1e-6, self.max_search_size_x * pool.price(), self.search_iterations
        )

    @staticmethod
    def _binary_search_max(
        f, lo: float, hi: float, iters: int
    ) -> tuple[float, float]:
        """
        Find the maximum of a unimodal function f on [lo, hi] via ternary
        search (golden-section would also work).
        """
        best_x = lo
        best_y = f(lo)
        for _ in range(iters):
            m1 = lo + (hi - lo) / 3.0
            m2 = hi - (hi - lo) / 3.0
            f1 = f(m1)
            f2 = f(m2)
            if f1 > best_y:
                best_y = f1
                best_x = m1
            if f2 > best_y:
                best_y = f2
                best_x = m2
            if f1 < f2:
                lo = m1
            else:
                hi = m2
        return best_x, best_y
