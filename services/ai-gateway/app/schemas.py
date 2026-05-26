"""
app/schemas.py — request / response pydantic v2 models.

Every shape here mirrors ``docs/api-contract.md``. The Go control-plane
proxies ``/api/v1/...`` to these routes (minus the prefix) so field names
MUST match the contract verbatim — the UI relies on them.

Style:
- pydantic v2 (``model_config = ConfigDict(...)``)
- type hints everywhere
- ``Field(..., description=...)`` for OpenAPI docs
"""

from __future__ import annotations

from typing import Any, Literal

from pydantic import BaseModel, ConfigDict, Field


# =============================================================================
# Shared mixin
# =============================================================================


class _StrictModel(BaseModel):
    """Pydantic model base: forbid unknown keys, allow JSON serialization."""

    model_config = ConfigDict(extra="forbid", populate_by_name=True)


class _LenientModel(BaseModel):
    """Pydantic model base: tolerate extra keys (forward compatibility)."""

    model_config = ConfigDict(extra="ignore", populate_by_name=True)


# =============================================================================
# AMM — V2
# =============================================================================


SwapSide = Literal["x_for_y", "y_for_x"]


class V2SwapRequest(_StrictModel):
    """V2 CPMM swap input. See ``ai.web3.amm_py.ConstantProductPool``."""

    reserve_x: float = Field(..., gt=0, description="Token X reserve")
    reserve_y: float = Field(..., gt=0, description="Token Y reserve")
    fee_bps: float = Field(..., ge=0, le=10_000, description="Fee in basis points")
    amount_in: float = Field(..., gt=0, description="Input amount (denominated in `side`'s 'in' token)")
    side: SwapSide = Field(..., description="x_for_y: pay X, receive Y. y_for_x: vice versa.")


class V2SwapResponse(_LenientModel):
    """V2 CPMM swap result.

    Matches docs/api-contract.md::AMM block exactly.
    """

    amount_out: float
    new_reserve_x: float
    new_reserve_y: float
    price_impact_bps: float
    effective_price: float
    mid_before: float
    mid_after: float
    k_before: float
    k_after: float


# =============================================================================
# AMM — V3 (concentrated liquidity, single-position model)
# =============================================================================


class V3SwapRequest(_StrictModel):
    """V3 concentrated-liquidity swap input.

    ``sqrt_p_x96`` is the Q64.96-style price encoding: ``sqrt_p_x96 = sqrt(price) * 2^96``.
    The route accepts either Q64.96 *or* a plain ``sqrt(price)`` float and disambiguates
    by magnitude (anything > 1e12 is treated as Q64.96).
    """

    sqrt_p_x96: float = Field(..., gt=0, description="Current sqrt(price) (plain float or Q64.96)")
    liquidity: float = Field(..., gt=0, description="L for this tick range")
    tick_current: int = Field(..., description="Current tick index")
    tick_lower: int = Field(..., description="Lower tick bound of the position")
    tick_upper: int = Field(..., description="Upper tick bound")
    fee_bps: float = Field(..., ge=0, le=10_000, description="Fee in basis points")
    amount_in: float = Field(..., gt=0, description="Input amount")
    side: SwapSide = Field(..., description="Direction")


class V3SwapResponse(_LenientModel):
    """V3 swap result."""

    amount_out: float
    new_sqrt_p_x96: float
    new_tick: int
    ticks_crossed: int
    price_impact_bps: float
    effective_price: float


# =============================================================================
# AMM — LP / impermanent loss
# =============================================================================


class LpIlRequest(_StrictModel):
    """Inputs for the closed-form impermanent-loss calculation."""

    price_t0: float = Field(..., gt=0, description="Price at deposit time")
    price_t1: float = Field(..., gt=0, description="Price at withdrawal time")


class LpIlResponse(_LenientModel):
    """IL result with both LP and HODL valuations.

    Starting capital is normalized to 1 quote unit. Quote units == token Y.
    ``il_pct`` is signed; negative numbers indicate a loss.
    """

    il_pct: float
    value_lp_quote: float
    value_hodl_quote: float


# =============================================================================
# Web3 — Arbitrage
# =============================================================================


class PoolSpec(_StrictModel):
    """Inline pool spec used by the Web3 endpoints."""

    reserve_x: float = Field(..., gt=0)
    reserve_y: float = Field(..., gt=0)
    fee_bps: float = Field(..., ge=0, le=10_000)


class ArbitrageRequest(_StrictModel):
    """Scan a CEX top-of-book + DEX pool for arbitrage."""

    cex_bid: float = Field(..., gt=0)
    cex_ask: float = Field(..., gt=0)
    pool: PoolSpec


class ArbitrageResponse(_LenientModel):
    """Arbitrage scan output."""

    direction: Literal["none", "cex_to_dex", "dex_to_cex"]
    profitable: bool
    optimal_size: float
    profit_quote: float
    marginal_dex_price: float


# =============================================================================
# Web3 — Sandwich
# =============================================================================


class SandwichRequest(_StrictModel):
    """Simulate a sandwich attack against ``victim_dx`` of X."""

    pool: PoolSpec
    victim_dx: float = Field(..., gt=0)
    attacker_capital_x: float = Field(..., gt=0, description="Cap on the front-run size")


class SandwichTrade(_LenientModel):
    """One leg of the sandwich."""

    actor: Literal["attacker_frontrun", "victim", "attacker_backrun"]
    side: SwapSide
    amount_in: float
    amount_out: float
    mid_after: float


class SandwichResponse(_LenientModel):
    """Sandwich simulation result."""

    attacker_profit: float
    victim_loss: float
    victim_received: float
    trades: list[SandwichTrade]


# =============================================================================
# Web3 — Batch auction
# =============================================================================


class BatchOrderSpec(_StrictModel):
    """One batch-auction order (price/qty pair)."""

    price: float = Field(..., gt=0)
    qty: float = Field(..., gt=0)


class BatchAuctionRequest(_StrictModel):
    """Inputs to the uniform-clearing-price batch auction."""

    bids: list[BatchOrderSpec] = Field(default_factory=list)
    asks: list[BatchOrderSpec] = Field(default_factory=list)


class BatchAuctionResponse(_LenientModel):
    """Cleared batch summary."""

    clearing_price: float
    matched_qty: float
    total_surplus: float
    fully_cow_matched_pct: float
    residual_bids: float
    residual_asks: float


# =============================================================================
# Games — Regret matching
# =============================================================================


OpponentStrategy = Literal["uniform", "best_response"]


class RegretMatchingRequest(_StrictModel):
    """Regret-matching loop input.

    ``payoff_matrix`` is the player-1 matrix (zero-sum unless an opponent
    strategy is specified). Each row is one of P1's pure strategies.
    """

    payoff_matrix: list[list[float]]
    steps: int = Field(..., gt=0, le=200_000)
    opponent_strategy: OpponentStrategy | None = None


class RegretMatchingResponse(_LenientModel):
    """Regret-matching loop output."""

    final_strategy: list[float]
    average_strategy: list[float]
    regret_history: list[float]
    exploitability: float


class TournamentSampleResponse(_LenientModel):
    """Canned tournament for the UI dashboard."""

    agents: list[str]
    matrix: list[list[float]]
    meta_nash: list[float]
    exploitability: float
    regret_curve: list[dict[str, float]]


class CournotEquilibriumRequest(_StrictModel):
    """N-player symmetric Cournot equilibrium input."""

    a: float = Field(..., gt=0, description="Inverse-demand intercept")
    b: float = Field(..., gt=0, description="Inverse-demand slope")
    c: float = Field(..., ge=0, description="Constant marginal cost")
    n_players: int = Field(..., ge=2, le=500)
    max_players: int = Field(default=20, ge=2, le=500)


class CournotPoint(_LenientModel):
    """One point on the N-player Cournot curve."""

    n_players: int
    q_per_firm: float
    total_q: float
    price: float
    profit_per_firm: float


class CournotEquilibriumResponse(_LenientModel):
    """N-player symmetric Cournot equilibrium output."""

    q_per_firm: float
    total_q: float
    price: float
    profit_per_firm: float
    points: list[CournotPoint]


# =============================================================================
# Committee
# =============================================================================


class CommitteeInvestigateRequest(_StrictModel):
    """LLM committee investigation request."""

    query: str = Field(..., min_length=1, max_length=4_000)
    context_files: list[str] | None = None


class TranscriptEntry(_LenientModel):
    """One utterance in the committee transcript."""

    agent: str
    role: str
    content: str
    confidence: float | None = None
    ts: str


class CommitteeInvestigateResponse(_LenientModel):
    """Committee response."""

    transcript: list[TranscriptEntry]
    overall_confidence: float
    experiment_config: dict[str, Any] | None = None
    demo_mode: bool


class ApprovalItem(_LenientModel):
    """One pending approval queue entry."""

    id: str
    requested_at: str
    agent: str
    action: str
    payload: dict[str, Any]
    risk_score: float


class ApprovalsResponse(_LenientModel):
    """Approval queue snapshot."""

    pending: list[ApprovalItem]


class ApprovalDecisionRequest(_StrictModel):
    """Approve or reject one queued action."""

    decision: Literal["approve", "reject"]
    actor: str = Field(..., min_length=1, max_length=200)
    reason: str | None = Field(default=None, max_length=1_000)


class ApprovalDecisionResponse(_LenientModel):
    """Approval decision acknowledgement."""

    ok: bool
    id: str
    decision: Literal["approve", "reject"]


# =============================================================================
# RAG
# =============================================================================


class RagSearchRequest(_StrictModel):
    """RAG search inputs."""

    query: str = Field(..., min_length=1, max_length=2_000)
    k: int | None = Field(default=5, ge=1, le=50)


class RagResult(_LenientModel):
    """One RAG result row."""

    path: str
    score: float
    snippet: str


class RagSearchResponse(_LenientModel):
    """RAG search results."""

    results: list[RagResult]


# =============================================================================
# Meta
# =============================================================================


class HealthResponse(_LenientModel):
    """Health-check response."""

    ai_gateway: Literal["ok"]
    demo_mode: bool


class VersionResponse(_LenientModel):
    """Service version + dependency capability summary."""

    name: str
    version: str
    capabilities: dict[str, bool]
