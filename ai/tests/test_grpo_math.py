"""tests/test_grpo_math.py - GRPO core math (no CUDA required)."""

from __future__ import annotations

import pytest

torch = pytest.importorskip("torch")

from ai.algorithms.grpo import compute_group_advantages  # noqa: E402


def test_group_advantage_mean_zero() -> None:
    """Normalized advantages should have mean ~ 0."""
    rewards = torch.tensor([1.0, 2.0, 3.0, 4.0, 5.0])
    adv = compute_group_advantages(rewards)
    assert torch.abs(adv.mean()) < 1e-6


def test_group_advantage_unit_std() -> None:
    """Normalized advantages should have std ~ 1."""
    rewards = torch.tensor([1.0, 2.0, 3.0, 4.0, 5.0])
    adv = compute_group_advantages(rewards)
    # unbiased=False for numerical convenience.
    assert abs(float(adv.std(unbiased=False)) - 1.0) < 1e-5


def test_group_advantage_single_zero() -> None:
    """Single trajectory -> advantage = 0."""
    rewards = torch.tensor([3.14])
    adv = compute_group_advantages(rewards)
    assert torch.all(adv == 0.0)


def test_group_advantage_constant_rewards() -> None:
    """All trajectories share the reward -> advantage ~ 0 (eps guards div-by-0)."""
    rewards = torch.tensor([2.0, 2.0, 2.0])
    adv = compute_group_advantages(rewards)
    # std = 0, so (R - mu) / eps is near 0.
    assert torch.all(torch.abs(adv) < 1e-3)


def test_group_advantage_positive_for_above_mean() -> None:
    rewards = torch.tensor([1.0, 5.0, 9.0])
    adv = compute_group_advantages(rewards)
    assert adv[0] < 0
    assert adv[1] == pytest.approx(0.0, abs=1e-5)
    assert adv[2] > 0
