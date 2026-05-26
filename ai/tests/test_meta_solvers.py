"""tests/test_meta_solvers.py - modern empirical-game solver tests."""

from __future__ import annotations

import numpy as np
import pytest

from ai.game_theory.meta_solvers import (
    LogitQREConfig,
    OMDConfig,
    alpharank_symmetric,
    logit_quantal_response_equilibrium,
    nash_conv_general_sum,
    optimistic_mirror_descent_zero_sum,
    response_graph_symmetric,
    sink_strongly_connected_components,
)
from ai.game_theory.payoff_matrix import PayoffMatrix


def test_general_sum_nash_conv_zero_for_mutual_best_response() -> None:
    # Coordination game: both choosing action 0 is a pure Nash equilibrium.
    p1 = np.array([[3.0, 0.0], [0.0, 2.0]])
    p2 = np.array([[3.0, 0.0], [0.0, 2.0]])
    payoff = PayoffMatrix(p1, p2)
    sigma = np.array([1.0, 0.0])

    assert nash_conv_general_sum(payoff, sigma, sigma) == pytest.approx(0.0)


def test_general_sum_nash_conv_detects_deviation_gain() -> None:
    p1 = np.array([[4.0, 0.0], [0.0, 1.0]])
    p2 = np.array([[4.0, 0.0], [0.0, 1.0]])
    payoff = PayoffMatrix(p1, p2)
    mixed = np.array([0.5, 0.5])

    assert nash_conv_general_sum(payoff, mixed, mixed) > 1.0


def test_omd_solves_matching_pennies_to_low_nash_conv() -> None:
    p1 = np.array([[+1.0, -1.0], [-1.0, +1.0]])

    sigma1, sigma2, history = optimistic_mirror_descent_zero_sum(
        p1,
        OMDConfig(eta=0.15, iterations=2_000, history_points=10),
    )

    assert np.allclose(sigma1, [0.5, 0.5], atol=0.05)
    assert np.allclose(sigma2, [0.5, 0.5], atol=0.05)
    assert history[-1] < 0.1


def test_logit_qre_returns_uniform_for_matching_pennies() -> None:
    p1 = np.array([[+1.0, -1.0], [-1.0, +1.0]])
    payoff = PayoffMatrix.zero_sum(p1)

    sigma1, sigma2, residual = logit_quantal_response_equilibrium(
        payoff,
        LogitQREConfig(temperature=0.5, damping=0.5),
    )

    assert np.allclose(sigma1, [0.5, 0.5], atol=1e-6)
    assert np.allclose(sigma2, [0.5, 0.5], atol=1e-6)
    assert residual < 1e-9


def test_alpharank_is_uniform_on_rps_cycle() -> None:
    rps = np.array([
        [0.0, -1.0, 1.0],
        [1.0, 0.0, -1.0],
        [-1.0, 1.0, 0.0],
    ])

    result = alpharank_symmetric(rps, alpha=25.0)

    assert np.allclose(result.stationary, [1 / 3, 1 / 3, 1 / 3], atol=1e-3)
    assert result.sink_components == [[0, 1, 2]]


def test_alpharank_promotes_dominant_strategy() -> None:
    dominant = np.array([
        [0.0, 1.0, 1.0],
        [-1.0, 0.0, 1.0],
        [-1.0, -1.0, 0.0],
    ])

    result = alpharank_symmetric(dominant, alpha=30.0)

    assert result.ranking()[0] == 0
    assert result.stationary[0] > 0.8
    assert result.stationary[2] < result.stationary[1] < result.stationary[0]


def test_response_graph_sink_sccs_track_cycles() -> None:
    graph = response_graph_symmetric(np.array([
        [0.0, -1.0, 1.0],
        [1.0, 0.0, -1.0],
        [-1.0, 1.0, 0.0],
    ]))

    assert graph.dtype == bool
    assert sink_strongly_connected_components(graph) == [[0, 1, 2]]
