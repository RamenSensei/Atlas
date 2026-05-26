"""Modern empirical-game meta-solvers and diagnostics.

The existing PSRO implementation solves small zero-sum meta-games exactly via
linear programming. Real strategy populations in market simulations are often
noisy, non-zero-sum, and too large for a single exact solver to be the only
diagnostic. This module adds practical 2025-era tools used around empirical
games:

- optimistic mirror descent for large zero-sum meta-games;
- logit / quantal-response fixed points for general-sum payoff pairs;
- NashConv for general-sum two-player normal-form games;
- a single-population AlphaRank-style evolutionary ranking and response graph.

All routines are torch-free and deterministic, so they can run in CI and inside
the tournament pipeline.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from ai.game_theory.payoff_matrix import PayoffMatrix
from ai.game_theory.regret_matching import nash_conv_zero_sum


@dataclass(frozen=True)
class OMDConfig:
    """Optimistic mirror descent settings for zero-sum matrix games."""

    eta: float = 0.08
    iterations: int = 5_000
    history_points: int = 50
    use_average: bool = True


@dataclass(frozen=True)
class LogitQREConfig:
    """Fixed-point settings for logit/quantal-response equilibrium."""

    temperature: float = 0.25
    damping: float = 0.35
    max_iter: int = 2_000
    tol: float = 1e-10


@dataclass(frozen=True)
class AlphaRankResult:
    """Evolutionary ranking result for a symmetric empirical game."""

    stationary: np.ndarray
    transition_matrix: np.ndarray
    response_graph: np.ndarray
    sink_components: list[list[int]]

    def ranking(self) -> list[int]:
        """Strategy indices ordered from most to least persistent."""
        return list(np.argsort(-self.stationary))


def nash_conv_general_sum(
    payoff: PayoffMatrix,
    sigma1: np.ndarray,
    sigma2: np.ndarray,
) -> float:
    """Sum of unilateral best-response gains in a two-player general-sum game."""
    A = np.asarray(payoff.p1_payoffs, dtype=float)
    B = np.asarray(payoff.p2_payoffs, dtype=float)
    sigma1 = _normalise_simplex(sigma1)
    sigma2 = _normalise_simplex(sigma2)

    current_p1 = float(sigma1 @ A @ sigma2)
    current_p2 = float(sigma1 @ B @ sigma2)
    br_p1 = float(np.max(A @ sigma2))
    br_p2 = float(np.max(sigma1 @ B))
    return max(0.0, br_p1 - current_p1) + max(0.0, br_p2 - current_p2)


def optimistic_mirror_descent_zero_sum(
    payoff_p1: np.ndarray,
    cfg: OMDConfig | None = None,
) -> tuple[np.ndarray, np.ndarray, list[float]]:
    """Approximate a zero-sum Nash strategy with optimistic multiplicative weights.

    OMD is useful when a PSRO population grows large enough that repeatedly
    solving a linear program becomes inconvenient, or when the payoff matrix is
    updated online and a warm-startable first-order solver is preferred.
    """
    cfg = cfg or OMDConfig()
    A = np.asarray(payoff_p1, dtype=float)
    n, m = A.shape
    x = np.full(n, 1.0 / n)
    y = np.full(m, 1.0 / m)
    avg_x = np.zeros(n)
    avg_y = np.zeros(m)
    prev_grad_x = np.zeros(n)
    prev_grad_y = np.zeros(m)
    history: list[float] = []
    period = max(cfg.iterations // max(cfg.history_points, 1), 1)

    for t in range(cfg.iterations):
        grad_x = A @ y
        grad_y = x @ A

        x = _multiplicative_update(x, cfg.eta * (2.0 * grad_x - prev_grad_x))
        y = _multiplicative_update(y, -cfg.eta * (2.0 * grad_y - prev_grad_y))

        prev_grad_x = grad_x
        prev_grad_y = grad_y
        avg_x += x
        avg_y += y

        if (t + 1) % period == 0:
            sx = avg_x / float(t + 1) if cfg.use_average else x
            sy = avg_y / float(t + 1) if cfg.use_average else y
            history.append(nash_conv_zero_sum(A, sx, sy))

    if cfg.use_average:
        return _normalise_simplex(avg_x), _normalise_simplex(avg_y), history
    return x, y, history


def logit_quantal_response_equilibrium(
    payoff: PayoffMatrix,
    cfg: LogitQREConfig | None = None,
) -> tuple[np.ndarray, np.ndarray, float]:
    """Compute a damped logit/quantal-response fixed point for a bimatrix game.

    This is not a replacement for exact Nash solvers. It is a smooth behavioural
    equilibrium model that stays well-defined in noisy general-sum empirical
    games and becomes greedier as ``temperature`` approaches zero.
    """
    cfg = cfg or LogitQREConfig()
    if cfg.temperature <= 0:
        raise ValueError("temperature must be positive")
    if not 0 < cfg.damping <= 1:
        raise ValueError("damping must be in (0, 1]")

    A = np.asarray(payoff.p1_payoffs, dtype=float)
    B = np.asarray(payoff.p2_payoffs, dtype=float)
    n, m = A.shape
    sigma1 = np.full(n, 1.0 / n)
    sigma2 = np.full(m, 1.0 / m)
    residual = float("inf")

    for _ in range(cfg.max_iter):
        br1 = _softmax(A @ sigma2, temperature=cfg.temperature)
        br2 = _softmax(sigma1 @ B, temperature=cfg.temperature)
        next1 = (1.0 - cfg.damping) * sigma1 + cfg.damping * br1
        next2 = (1.0 - cfg.damping) * sigma2 + cfg.damping * br2
        residual = max(float(np.max(np.abs(next1 - sigma1))), float(np.max(np.abs(next2 - sigma2))))
        sigma1, sigma2 = next1, next2
        if residual < cfg.tol:
            break

    return _normalise_simplex(sigma1), _normalise_simplex(sigma2), residual


def alpharank_symmetric(
    payoff_p1: np.ndarray,
    *,
    alpha: float = 20.0,
    mutation_rate: float = 0.05,
    tol: float = 1e-12,
    max_iter: int = 10_000,
) -> AlphaRankResult:
    """Rank a symmetric strategy population with an AlphaRank-style Markov chain.

    The transition model is the single-population pairwise-comparison variant:
    a mutant strategy can invade a monomorphic resident population in proportion
    to a logistic transform of its payoff advantage. This captures the response
    graph and persistent cycles that Nash-only summaries hide.
    """
    A = np.asarray(payoff_p1, dtype=float)
    if A.ndim != 2 or A.shape[0] != A.shape[1]:
        raise ValueError("alpharank_symmetric expects a square symmetric-game payoff matrix")
    if not 0 < mutation_rate <= 1:
        raise ValueError("mutation_rate must be in (0, 1]")

    n = A.shape[0]
    transition = np.zeros((n, n))
    if n == 1:
        transition[0, 0] = 1.0
    else:
        for resident in range(n):
            for mutant in range(n):
                if resident == mutant:
                    continue
                advantage = A[mutant, resident] - A[resident, resident]
                fixation = _sigmoid(alpha * advantage)
                transition[resident, mutant] = mutation_rate * fixation / float(n - 1)
            transition[resident, resident] = 1.0 - float(transition[resident].sum())

    stationary = _stationary_distribution(transition, tol=tol, max_iter=max_iter)
    graph = response_graph_symmetric(A, tol=tol)
    sinks = sink_strongly_connected_components(graph)
    return AlphaRankResult(
        stationary=stationary,
        transition_matrix=transition,
        response_graph=graph,
        sink_components=sinks,
    )


def response_graph_symmetric(payoff_p1: np.ndarray, *, tol: float = 1e-12) -> np.ndarray:
    """Directed response graph for monomorphic states in a symmetric game."""
    A = np.asarray(payoff_p1, dtype=float)
    if A.ndim != 2 or A.shape[0] != A.shape[1]:
        raise ValueError("response graph expects a square payoff matrix")

    n = A.shape[0]
    graph = np.zeros((n, n), dtype=bool)
    for resident in range(n):
        for mutant in range(n):
            if resident == mutant:
                continue
            graph[resident, mutant] = A[mutant, resident] > A[resident, resident] + tol
    return graph


def sink_strongly_connected_components(graph: np.ndarray) -> list[list[int]]:
    """Return sink SCCs from a directed graph adjacency matrix."""
    adjacency = np.asarray(graph, dtype=bool)
    n = adjacency.shape[0]
    index = 0
    stack: list[int] = []
    on_stack = [False] * n
    indices = [-1] * n
    lowlink = [0] * n
    components: list[list[int]] = []

    def strongconnect(v: int) -> None:
        nonlocal index
        indices[v] = index
        lowlink[v] = index
        index += 1
        stack.append(v)
        on_stack[v] = True

        for w in np.flatnonzero(adjacency[v]):
            w = int(w)
            if indices[w] == -1:
                strongconnect(w)
                lowlink[v] = min(lowlink[v], lowlink[w])
            elif on_stack[w]:
                lowlink[v] = min(lowlink[v], indices[w])

        if lowlink[v] == indices[v]:
            component: list[int] = []
            while True:
                w = stack.pop()
                on_stack[w] = False
                component.append(w)
                if w == v:
                    break
            components.append(sorted(component))

    for v in range(n):
        if indices[v] == -1:
            strongconnect(v)

    component_id = {}
    for cid, component in enumerate(components):
        for node in component:
            component_id[node] = cid

    sink_components: list[list[int]] = []
    for cid, component in enumerate(components):
        has_outgoing = False
        for node in component:
            for neighbour in np.flatnonzero(adjacency[node]):
                if component_id[int(neighbour)] != cid:
                    has_outgoing = True
                    break
            if has_outgoing:
                break
        if not has_outgoing:
            sink_components.append(component)
    return sorted(sink_components, key=lambda c: (len(c), c))


def _softmax(values: np.ndarray, *, temperature: float) -> np.ndarray:
    scaled = np.asarray(values, dtype=float) / temperature
    scaled = scaled - float(np.max(scaled))
    probs = np.exp(scaled)
    return _normalise_simplex(probs)


def _multiplicative_update(strategy: np.ndarray, update: np.ndarray) -> np.ndarray:
    logits = np.log(np.maximum(strategy, 1e-300)) + update
    logits = logits - float(np.max(logits))
    return _normalise_simplex(np.exp(logits))


def _normalise_simplex(values: np.ndarray) -> np.ndarray:
    arr = np.asarray(values, dtype=float).copy()
    arr = np.maximum(arr, 0.0)
    total = float(arr.sum())
    if total <= 1e-15:
        return np.full(arr.shape[0], 1.0 / arr.shape[0])
    return arr / total


def _sigmoid(x: float) -> float:
    if x >= 0:
        z = np.exp(-x)
        return float(1.0 / (1.0 + z))
    z = np.exp(x)
    return float(z / (1.0 + z))


def _stationary_distribution(
    transition: np.ndarray,
    *,
    tol: float,
    max_iter: int,
) -> np.ndarray:
    n = transition.shape[0]
    dist = np.full(n, 1.0 / n)
    for _ in range(max_iter):
        next_dist = dist @ transition
        if float(np.max(np.abs(next_dist - dist))) < tol:
            return _normalise_simplex(next_dist)
        dist = next_dist
    return _normalise_simplex(dist)
