"""
app/routes/games.py — Game theory endpoints.

Wraps :func:`ai.game_theory.regret_matching.regret_matching_loop` for the
play endpoint, and :func:`ai.game_theory.exploitability` for the metric.

The tournament sample is a canned PSRO-style fixture so the UI dashboard
has a deterministic story while no real tournament data is loaded.
"""

from __future__ import annotations

import logging

import numpy as np
from fastapi import APIRouter, HTTPException, status

from ai.game_theory.exploitability import (
    exploitability_matrix_game,
    solve_nash_zero_sum,
)
from ai.game_theory.regret_matching import RegretMatcher, nash_conv_zero_sum
from app.schemas import (
    CournotEquilibriumRequest,
    CournotEquilibriumResponse,
    CournotPoint,
    RegretMatchingRequest,
    RegretMatchingResponse,
    TournamentSampleResponse,
)

_log = logging.getLogger(__name__)

router = APIRouter(tags=["games"])


# =============================================================================
# POST /games/regret_matching/play
# =============================================================================


@router.post("/games/regret_matching/play", response_model=RegretMatchingResponse)
def regret_matching_play(req: RegretMatchingRequest) -> RegretMatchingResponse:
    """
    Run a regret-matching self-play loop on ``req.payoff_matrix``.

    Behaviour:
    - ``opponent_strategy=None`` (default): zero-sum two-player self-play.
      Both players run regret matching; we report player 1's strategies.
    - ``opponent_strategy="uniform"``: fixed uniform opponent.
    - ``opponent_strategy="best_response"``: opponent best-responds each step
      to player 1's current strategy (worst-case for P1).

    ``regret_history`` samples NashConv (or per-step regret for the
    fixed-opponent cases) ~100 times across the run.
    """
    matrix = _validate_matrix(req.payoff_matrix)
    n_rows, n_cols = matrix.shape
    rng = np.random.default_rng(42)
    rm = RegretMatcher(n_actions=n_rows)
    sample_every = max(1, req.steps // 100)
    history: list[float] = []

    if req.opponent_strategy is None:
        # Zero-sum two-player self-play.
        rm_opp = RegretMatcher(n_actions=n_cols)
        for t in range(req.steps):
            s1 = rm.current_strategy()
            s2 = rm_opp.current_strategy()
            a1 = int(rng.choice(n_rows, p=s1))
            a2 = int(rng.choice(n_cols, p=s2))
            u1 = matrix[:, a2]
            u2 = -matrix[a1, :]
            rm.observe(u1, a1)
            rm_opp.observe(u2, a2)
            if (t + 1) % sample_every == 0:
                avg1 = rm.average_strategy()
                avg2 = rm_opp.average_strategy()
                history.append(float(nash_conv_zero_sum(matrix, avg1, avg2)))
        exploit = float(
            exploitability_matrix_game(matrix, rm.average_strategy(), rm_opp.average_strategy())
        )
    elif req.opponent_strategy == "uniform":
        s2 = np.full(n_cols, 1.0 / n_cols)
        for t in range(req.steps):
            s1 = rm.current_strategy()
            a1 = int(rng.choice(n_rows, p=s1))
            a2 = int(rng.choice(n_cols, p=s2))
            u1 = matrix[:, a2]
            rm.observe(u1, a1)
            if (t + 1) % sample_every == 0:
                history.append(float(np.max(np.maximum(0.0, rm.cumulative_regret) / (t + 1))))
        exploit = _exploit_vs_fixed(matrix, rm.average_strategy(), s2)
    elif req.opponent_strategy == "best_response":
        for t in range(req.steps):
            s1 = rm.current_strategy()
            # Opponent best-responds to s1: minimize p1's expected reward.
            opp_payoff = -s1 @ matrix
            best_response = int(np.argmax(opp_payoff))
            s2 = np.zeros(n_cols)
            s2[best_response] = 1.0
            a1 = int(rng.choice(n_rows, p=s1))
            u1 = matrix[:, best_response]
            rm.observe(u1, a1)
            if (t + 1) % sample_every == 0:
                history.append(float(np.max(np.maximum(0.0, rm.cumulative_regret) / (t + 1))))
        exploit = _exploit_vs_fixed(matrix, rm.average_strategy(), s2)
    else:  # pragma: no cover — pydantic Literal guards this
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail=f"unknown opponent_strategy: {req.opponent_strategy}",
        )

    return RegretMatchingResponse(
        final_strategy=[float(x) for x in rm.current_strategy()],
        average_strategy=[float(x) for x in rm.average_strategy()],
        regret_history=history,
        exploitability=float(exploit),
    )


# =============================================================================
# GET /games/tournament/sample
# =============================================================================


@router.get("/games/tournament/sample", response_model=TournamentSampleResponse)
def tournament_sample() -> TournamentSampleResponse:
    """
    Return a canned 3-agent tournament (rock-paper-scissors style) for the UI.

    Uses the actual :func:`solve_nash_zero_sum` solver against the canonical
    RPS payoff matrix so the meta-Nash and exploitability are mathematically
    correct, even though the agents are placeholders.
    """
    matrix = np.array(
        [
            [0.0, -1.0, 1.0],   # rock vs (rock, paper, scissors)
            [1.0, 0.0, -1.0],   # paper
            [-1.0, 1.0, 0.0],   # scissors
        ]
    )
    sigma1, _sigma2, _value = solve_nash_zero_sum(matrix)
    exploit = float(exploitability_matrix_game(matrix, sigma1, sigma1))
    # Synthesize a regret curve: 1/sqrt(t) decay.
    curve = [
        {"step": float(step), "regret": 1.0 / (1.0 + (step ** 0.5))}
        for step in range(0, 1001, 50)
    ]
    return TournamentSampleResponse(
        agents=["rock_agent", "paper_agent", "scissors_agent"],
        matrix=[[float(v) for v in row] for row in matrix],
        meta_nash=[float(x) for x in sigma1],
        exploitability=exploit,
        regret_curve=curve,
    )


# =============================================================================
# POST /games/cournot/equilibrium
# =============================================================================


@router.post("/games/cournot/equilibrium", response_model=CournotEquilibriumResponse)
def cournot_equilibrium(req: CournotEquilibriumRequest) -> CournotEquilibriumResponse:
    """
    Compute the symmetric N-player Cournot equilibrium.

    For inverse demand ``p(Q)=max(0, a-bQ)`` and constant marginal cost ``c``,
    each firm produces ``q_i=max(0, (a-c)/((N+1)b))``.
    """
    if req.max_players < req.n_players:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="max_players must be >= n_players",
        )
    selected = _cournot_point(req.a, req.b, req.c, req.n_players)
    points = [
        _cournot_point(req.a, req.b, req.c, n_players)
        for n_players in range(2, req.max_players + 1)
    ]
    return CournotEquilibriumResponse(
        q_per_firm=selected.q_per_firm,
        total_q=selected.total_q,
        price=selected.price,
        profit_per_firm=selected.profit_per_firm,
        points=points,
    )


# =============================================================================
# Helpers
# =============================================================================


def _validate_matrix(rows: list[list[float]]) -> np.ndarray:
    """Coerce the JSON payload into a 2D float ``np.ndarray`` or 400."""
    if not rows or not all(rows) or not rows[0]:
        raise HTTPException(
            status_code=status.HTTP_400_BAD_REQUEST,
            detail="payoff_matrix must be a non-empty 2D array",
        )
    width = len(rows[0])
    for r in rows:
        if len(r) != width:
            raise HTTPException(
                status_code=status.HTTP_400_BAD_REQUEST,
                detail="payoff_matrix rows must all have the same width",
            )
    return np.asarray(rows, dtype=float)


def _exploit_vs_fixed(matrix: np.ndarray, sigma1: np.ndarray, sigma2: np.ndarray) -> float:
    """
    Single-side exploitability: how much P1 could improve by best-responding
    to ``sigma2``. Useful when the opponent is fixed (uniform / best-response).
    """
    cur = float(sigma1 @ matrix @ sigma2)
    best = float(np.max(matrix @ sigma2))
    return max(0.0, best - cur)


def _cournot_point(a: float, b: float, c: float, n_players: int) -> CournotPoint:
    q_per_firm = max(0.0, (a - c) / ((n_players + 1) * b))
    total_q = q_per_firm * n_players
    price = max(0.0, a - b * total_q)
    profit_per_firm = max(0.0, (price - c) * q_per_firm)
    return CournotPoint(
        n_players=n_players,
        q_per_firm=float(q_per_firm),
        total_q=float(total_q),
        price=float(price),
        profit_per_firm=float(profit_per_firm),
    )
