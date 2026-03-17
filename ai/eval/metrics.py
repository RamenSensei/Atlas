"""Evaluation metrics for execution and market-making strategies.

Standard market microstructure metrics following Almgren & Chriss
(2000), Cont (2011) and Cartea & Jaimungal (2015):

- Implementation Shortfall (IS): decision price vs realised average fill.
- Slippage: IS expressed in bps of the decision price.
- Realized spread: maker half-spread net of adverse selection.
- Adverse selection: short-horizon mid drift against the maker.
- Sharpe ratio: annualised mean / std of returns.
- Inventory metrics: max |inv|, fraction of time at flat.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import numpy as np


# =============================================================================
# Sharpe
# =============================================================================


def sharpe_ratio(returns: np.ndarray, periods_per_year: int = 252 * 24 * 60) -> float:
    """Annualised Sharpe ratio.

    Parameters
    ----------
    returns : array-like
        Per-period returns.
    periods_per_year : int
        Number of periods in a year. Defaults to per-minute crypto
        (24/7 markets, 252 trading days). Use ``252`` for daily returns.
    """
    if len(returns) < 2:
        return 0.0
    mean = float(np.mean(returns))
    std = float(np.std(returns, ddof=1))
    if std < 1e-12:
        return 0.0
    return mean / std * math.sqrt(periods_per_year)


# =============================================================================
# Execution metrics
# =============================================================================


@dataclass
class ExecutionMetrics:
    """Summary of execution-policy performance."""

    total_qty_target: float
    total_qty_filled: float
    avg_fill_price: float
    decision_price: float
    # Positive shortfall = paid more than the decision price (when buying).
    implementation_shortfall: float
    slippage_bps: float
    fill_ratio: float
    n_trades: int


def compute_execution_metrics(
    *,
    decision_price: float,
    side: str,
    fills: list[tuple[float, float]],   # [(price, qty), ...]
    target_qty: float,
) -> ExecutionMetrics:
    """Compute IS and slippage from a sequence of (price, qty) fills.

    Parameters
    ----------
    side : {"buy", "sell"}
        Sign convention: a positive shortfall means an unfavourable
        execution (bought above / sold below the decision price).
    """
    if not fills:
        return ExecutionMetrics(
            total_qty_target=target_qty,
            total_qty_filled=0.0,
            avg_fill_price=0.0,
            decision_price=decision_price,
            implementation_shortfall=0.0,
            slippage_bps=0.0,
            fill_ratio=0.0,
            n_trades=0,
        )

    total_qty = sum(q for _, q in fills)
    avg_price = sum(p * q for p, q in fills) / total_qty if total_qty > 0 else 0.0

    sign = +1 if side == "buy" else -1
    is_cost = sign * (avg_price - decision_price) * total_qty
    slippage_bps = sign * (avg_price - decision_price) / decision_price * 10000 if decision_price > 0 else 0.0

    return ExecutionMetrics(
        total_qty_target=target_qty,
        total_qty_filled=total_qty,
        avg_fill_price=avg_price,
        decision_price=decision_price,
        implementation_shortfall=float(is_cost),
        slippage_bps=float(slippage_bps),
        fill_ratio=float(total_qty / target_qty) if target_qty > 0 else 0.0,
        n_trades=len(fills),
    )


# =============================================================================
# Market-making metrics
# =============================================================================


@dataclass
class MarketMakingMetrics:
    """Summary of market-making performance."""

    total_pnl: float
    realized_spread_bps: float
    adverse_selection_bps: float
    max_inventory_abs: float
    avg_inventory_abs: float
    inventory_zero_pct: float    # fraction of time spent near flat
    sharpe: float
    n_fills: int


def compute_market_making_metrics(
    *,
    pnl_series: np.ndarray,
    inventory_series: np.ndarray,
    fill_prices: np.ndarray,
    fill_qtys: np.ndarray,
    fill_sides: list[str],
    mid_at_fill: np.ndarray,
    mid_post_fill: np.ndarray,
    inventory_zero_threshold: float = 0.05,
) -> MarketMakingMetrics:
    """Compute market-making summary metrics.

    Realized spread (maker view, signed by taker side) and adverse
    selection are computed per fill, then expressed in bps of the
    contemporaneous mid. ``realized_spread = quoted_spread - adverse_selection``
    holds by construction.
    """
    if len(pnl_series) > 1:
        rets = np.diff(pnl_series)
        sharpe = sharpe_ratio(rets, periods_per_year=252 * 24 * 60)
    else:
        sharpe = 0.0

    if len(fill_prices) > 0:
        # Maker view: a taker buy hits our ask, a taker sell hits our bid.
        signs = np.array([+1.0 if s == "buy" else -1.0 for s in fill_sides])
        rs_per_share = (fill_prices - mid_post_fill) * signs
        rs_bps = float((rs_per_share / np.maximum(mid_at_fill, 1e-9)).mean() * 10000)

        # Adverse selection: post-fill mid movement against the maker.
        adv_per_share = (mid_post_fill - mid_at_fill) * signs
        adv_bps = float((adv_per_share / np.maximum(mid_at_fill, 1e-9)).mean() * 10000)
    else:
        rs_bps = 0.0
        adv_bps = 0.0

    abs_inv = np.abs(inventory_series)
    zero_pct = float((abs_inv < inventory_zero_threshold).mean()) if len(abs_inv) > 0 else 0.0

    return MarketMakingMetrics(
        total_pnl=float(pnl_series[-1] if len(pnl_series) > 0 else 0.0),
        realized_spread_bps=rs_bps,
        adverse_selection_bps=adv_bps,
        max_inventory_abs=float(abs_inv.max()) if len(abs_inv) > 0 else 0.0,
        avg_inventory_abs=float(abs_inv.mean()) if len(abs_inv) > 0 else 0.0,
        inventory_zero_pct=zero_pct,
        sharpe=sharpe,
        n_fills=int(len(fill_prices)),
    )
