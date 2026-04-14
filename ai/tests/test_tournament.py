"""tests/test_tournament.py - Tournament runner tests."""

from __future__ import annotations

import numpy as np

from ai.baselines import AvellanedaStoikovAgent, TWAPAgent, VWAPAgent
from ai.tournament.runner import run_pairwise_tournament


def test_tournament_payoff_matrix_shape() -> None:
    strats = {
        "twap": TWAPAgent(),
        "vwap": VWAPAgent(),
        "as": AvellanedaStoikovAgent(),
    }
    result = run_pairwise_tournament(strats, n_episodes_per_pair=3, episode_steps=10)
    assert result.payoff_p1.shape == (3, 3)
    assert result.payoff_p2.shape == (3, 3)
    assert result.strategy_names == ["twap", "vwap", "as"]


def test_tournament_raw_rewards_count() -> None:
    strats = {"a": TWAPAgent(), "b": TWAPAgent()}
    result = run_pairwise_tournament(strats, n_episodes_per_pair=5, episode_steps=8)
    for key, rs in result.raw_rewards.items():
        assert len(rs) == 5
        for r1, r2 in rs:
            assert np.isfinite(r1) and np.isfinite(r2)


def test_tournament_payoff_matrix_converts() -> None:
    strats = {"a": TWAPAgent(), "b": VWAPAgent()}
    result = run_pairwise_tournament(strats, n_episodes_per_pair=3, episode_steps=8)
    pm = result.to_payoff_matrix()
    assert pm.n_strategies() == 2
