"""
tests/test_games.py — regret matching + tournament sample.

Sanity checks the wrapper produces probability distributions and a
non-empty regret history.
"""

from __future__ import annotations

import math


def test_regret_matching_rps_zero_sum(client) -> None:
    """
    Classic Rock-Paper-Scissors. Regret matching converges to the (1/3, 1/3, 1/3)
    Nash. We only check the response shape and that probabilities sum to 1.
    """
    r = client.post(
        "/games/regret_matching/play",
        json={
            "payoff_matrix": [
                [0.0, -1.0, 1.0],
                [1.0, 0.0, -1.0],
                [-1.0, 1.0, 0.0],
            ],
            "steps": 500,
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    for key in (
        "final_strategy", "average_strategy", "regret_history", "exploitability",
    ):
        assert key in body
    assert math.isclose(sum(body["average_strategy"]), 1.0, abs_tol=1e-6)
    assert math.isclose(sum(body["final_strategy"]), 1.0, abs_tol=1e-6)
    assert len(body["regret_history"]) > 0


def test_regret_matching_uniform_opponent(client) -> None:
    """Best-response heuristic against a uniform opponent."""
    r = client.post(
        "/games/regret_matching/play",
        json={
            "payoff_matrix": [[2.0, 0.0], [0.0, 1.0]],
            "steps": 200,
            "opponent_strategy": "uniform",
        },
    )
    assert r.status_code == 200, r.text
    body = r.json()
    # P1 should learn to put more weight on row 0 (higher mean reward).
    assert body["average_strategy"][0] >= body["average_strategy"][1]


def test_regret_matching_bad_matrix(client) -> None:
    """Empty payoff matrix -> 400."""
    r = client.post(
        "/games/regret_matching/play",
        json={
            "payoff_matrix": [],
            "steps": 10,
        },
    )
    assert r.status_code == 400


def test_tournament_sample(client) -> None:
    """Canned tournament: 3 agents, meta_nash on the simplex, exploitability >= 0."""
    r = client.get("/games/tournament/sample")
    assert r.status_code == 200, r.text
    body = r.json()
    assert len(body["agents"]) == 3
    assert len(body["matrix"]) == 3
    assert len(body["meta_nash"]) == 3
    assert math.isclose(sum(body["meta_nash"]), 1.0, abs_tol=1e-6)
    assert body["exploitability"] >= 0.0
    assert len(body["regret_curve"]) > 0


def test_cournot_equilibrium_n_player(client) -> None:
    """N-player Cournot endpoint computes the closed-form equilibrium curve."""
    r = client.post(
        "/games/cournot/equilibrium",
        json={"a": 100, "b": 1, "c": 10, "n_players": 2, "max_players": 20},
    )
    assert r.status_code == 200, r.text
    body = r.json()
    assert math.isclose(body["q_per_firm"], 30.0, abs_tol=1e-9)
    assert math.isclose(body["total_q"], 60.0, abs_tol=1e-9)
    assert math.isclose(body["price"], 40.0, abs_tol=1e-9)
    assert len(body["points"]) == 19
    assert body["points"][0]["n_players"] == 2
    assert body["points"][-1]["n_players"] == 20
    assert body["points"][0]["q_per_firm"] > body["points"][-1]["q_per_firm"]


def test_cournot_bad_curve_bound(client) -> None:
    """The curve upper bound must include the selected N."""
    r = client.post(
        "/games/cournot/equilibrium",
        json={"a": 100, "b": 1, "c": 10, "n_players": 20, "max_players": 10},
    )
    assert r.status_code == 400
