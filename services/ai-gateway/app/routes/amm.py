"""
app/routes/amm.py — AMM endpoints (V2 CPMM, V3 concentrated, LP impermanent loss).

V2 delegates entirely to :class:`ai.web3.amm_py.ConstantProductPool`. V3 is
implemented inline (a single-position virtual-reserve swap) because the
Python plane does not yet expose a V3 module — the canonical V3 math lives
in ``crates/amm-sim/src/concentrated.rs``; this is a pure-Python port of
that, keeping the route handler self-contained.

LP/IL is the standard closed-form formula: for ``r = price_t1 / price_t0``,

    il_pct  =  2 * sqrt(r) / (1 + r) - 1

The LP value is normalized so 1 quote unit of starting capital splits 50/50
into the pool at ``price_t0``; HODL is the same starting basket priced at
``price_t1``.
"""

from __future__ import annotations

import logging
import math
from typing import Final

from fastapi import APIRouter, HTTPException, status

from ai.web3.amm_py import ConstantProductPool
from app.schemas import (
    LpIlRequest,
    LpIlResponse,
    V2SwapRequest,
    V2SwapResponse,
    V3SwapRequest,
    V3SwapResponse,
)

_log = logging.getLogger(__name__)

router = APIRouter(tags=["amm"])


# =============================================================================
# Constants
# =============================================================================


# Q64.96 scaling factor used by Uniswap V3 for sqrt(price). Any sqrt_p above
# this threshold (~1.6e18) is interpreted as Q64.96 fixed point; below as a
# plain ``sqrt(price)`` float. The check is conservative — real Q64.96 values
# can be much smaller, but we only care about disambiguating from typical UI
# inputs (rarely > 1e6).
_Q96: Final[float] = 2.0 ** 96
_Q96_THRESHOLD: Final[float] = 1e12


# =============================================================================
# POST /amm/v2/swap
# =============================================================================


@router.post("/amm/v2/swap", response_model=V2SwapResponse)
def v2_swap(req: V2SwapRequest) -> V2SwapResponse:
    """
    Execute a V2 (CPMM) swap.

    Implementation: :class:`ai.web3.amm_py.ConstantProductPool` (re-creates
    a pool from the request, swaps, then returns the new state). The pool
    is local to the request — no shared state across calls.
    """
    pool = ConstantProductPool.create(
        x=req.reserve_x, y=req.reserve_y, fee_bps=req.fee_bps,
    )
    mid_before = pool.price()
    k_before = pool.k()

    if req.side == "x_for_y":
        amount_out = pool.swap_x_to_y(req.amount_in)
    elif req.side == "y_for_x":
        amount_out = pool.swap_y_to_x(req.amount_in)
    else:  # pragma: no cover — pydantic Literal guards this
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail=f"unknown side: {req.side}",
        )

    mid_after = pool.price()
    # Price impact in bps: |mid_after - mid_before| / mid_before * 10000.
    price_impact_bps = abs(mid_after - mid_before) / max(mid_before, 1e-18) * 10_000.0
    effective_price = amount_out / req.amount_in if req.amount_in > 0 else 0.0

    return V2SwapResponse(
        amount_out=amount_out,
        new_reserve_x=pool.reserve_x,
        new_reserve_y=pool.reserve_y,
        price_impact_bps=price_impact_bps,
        effective_price=effective_price,
        mid_before=mid_before,
        mid_after=mid_after,
        k_before=k_before,
        k_after=pool.k(),
    )


# =============================================================================
# POST /amm/v3/swap
# =============================================================================


@router.post("/amm/v3/swap", response_model=V3SwapResponse)
def v3_swap(req: V3SwapRequest) -> V3SwapResponse:
    """
    Execute a V3-style swap (single-position concentrated liquidity).

    Math (mirrors ``crates/amm-sim/src/concentrated.rs``):

        x_for_y:  1/sqrt(p_new) = 1/sqrt(p_old) + dx_eff / L
                  dy             = L * (sqrt(p_old) - sqrt(p_new))
        y_for_x:  sqrt(p_new)    = sqrt(p_old) + dy_eff / L
                  dx             = L * (1/sqrt(p_old) - 1/sqrt(p_new))

    The swap saturates at the position bounds (``tick_lower`` /
    ``tick_upper``); ``ticks_crossed`` is 1 if we hit the bound, else 0
    (this simplified pool models only one position; cross-tick liquidity
    transitions are not supported).
    """
    sqrt_p = _normalize_sqrt_price(req.sqrt_p_x96)
    sqrt_p_lower = _tick_to_sqrt_price(req.tick_lower)
    sqrt_p_upper = _tick_to_sqrt_price(req.tick_upper)

    if sqrt_p_lower >= sqrt_p_upper:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail=f"tick_lower ({req.tick_lower}) must be < tick_upper ({req.tick_upper})",
        )
    if not (sqrt_p_lower <= sqrt_p <= sqrt_p_upper):
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail=(
                f"sqrt_p={sqrt_p} outside position range "
                f"[{sqrt_p_lower}, {sqrt_p_upper}]"
            ),
        )

    fee_mult = 1.0 - req.fee_bps / 10_000.0
    price_before = sqrt_p * sqrt_p
    ticks_crossed = 0

    if req.side == "x_for_y":
        # Swapping X in pushes price DOWN; clamp at sqrt_p_lower.
        dx_eff = req.amount_in * fee_mult
        inv_new = 1.0 / sqrt_p + dx_eff / req.liquidity
        sqrt_p_new = 1.0 / inv_new
        if sqrt_p_new < sqrt_p_lower:
            sqrt_p_new = sqrt_p_lower
            ticks_crossed = 1
        amount_out = req.liquidity * (sqrt_p - sqrt_p_new)
    elif req.side == "y_for_x":
        # Swapping Y in pushes price UP; clamp at sqrt_p_upper.
        dy_eff = req.amount_in * fee_mult
        sqrt_p_new = sqrt_p + dy_eff / req.liquidity
        if sqrt_p_new > sqrt_p_upper:
            sqrt_p_new = sqrt_p_upper
            ticks_crossed = 1
        amount_out = req.liquidity * (1.0 / sqrt_p - 1.0 / sqrt_p_new)
    else:  # pragma: no cover
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail=f"unknown side: {req.side}",
        )

    price_after = sqrt_p_new * sqrt_p_new
    price_impact_bps = abs(price_after - price_before) / max(price_before, 1e-18) * 10_000.0
    effective_price = amount_out / req.amount_in if req.amount_in > 0 else 0.0
    new_tick = _sqrt_price_to_tick(sqrt_p_new)
    new_sqrt_p_x96 = sqrt_p_new * _Q96 if req.sqrt_p_x96 > _Q96_THRESHOLD else sqrt_p_new

    return V3SwapResponse(
        amount_out=amount_out,
        new_sqrt_p_x96=new_sqrt_p_x96,
        new_tick=new_tick,
        ticks_crossed=ticks_crossed,
        price_impact_bps=price_impact_bps,
        effective_price=effective_price,
    )


# =============================================================================
# POST /amm/lp/il
# =============================================================================


@router.post("/amm/lp/il", response_model=LpIlResponse)
def lp_il(req: LpIlRequest) -> LpIlResponse:
    """
    Closed-form impermanent-loss calculation.

    Math:
        r = price_t1 / price_t0
        il_pct = 2 * sqrt(r) / (1 + r) - 1     (always <= 0)

    Normalization (starting capital = 1 quote unit):
        deposit half (= 0.5 quote) into X at price_t0 -> x0 = 0.5 / price_t0
        deposit half (= 0.5 quote) into Y             -> y0 = 0.5

        HODL:       value_hodl = x0 * price_t1 + y0
        Constant-product LP:
                    x1 = x0 * sqrt(price_t0 / price_t1)
                    y1 = y0 * sqrt(price_t1 / price_t0)
                    value_lp   = x1 * price_t1 + y1
    """
    r = req.price_t1 / req.price_t0
    il_pct = 2.0 * math.sqrt(r) / (1.0 + r) - 1.0

    x0 = 0.5 / req.price_t0
    y0 = 0.5
    value_hodl = x0 * req.price_t1 + y0

    x1 = x0 * math.sqrt(req.price_t0 / req.price_t1)
    y1 = y0 * math.sqrt(req.price_t1 / req.price_t0)
    value_lp = x1 * req.price_t1 + y1

    return LpIlResponse(
        il_pct=il_pct,
        value_lp_quote=value_lp,
        value_hodl_quote=value_hodl,
    )


# =============================================================================
# V3 helpers
# =============================================================================


def _normalize_sqrt_price(raw: float) -> float:
    """
    Accept either Q64.96 fixed point (``sqrt(price) * 2^96``) or a plain
    ``sqrt(price)`` float; return a plain float.

    Heuristic: anything > 1e12 is treated as Q64.96. Real UI inputs hover
    around 1 to a few hundred — well below the threshold — while Q64.96
    starts at ~7.9e28 for price = 1.
    """
    return raw / _Q96 if raw > _Q96_THRESHOLD else raw


def _tick_to_sqrt_price(tick: int) -> float:
    """V3 tick -> sqrt(price). ``price = 1.0001^tick``."""
    return math.pow(1.0001, tick * 0.5)


def _sqrt_price_to_tick(sqrt_p: float) -> int:
    """Inverse of :func:`_tick_to_sqrt_price`. Rounds toward negative infinity."""
    if sqrt_p <= 0:
        return 0
    return int(math.floor(2.0 * math.log(sqrt_p) / math.log(1.0001)))
