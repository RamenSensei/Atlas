"""tests/test_grpo_math.py - GRPO core math (no CUDA required)."""

from __future__ import annotations

import pytest

torch = pytest.importorskip("torch")

from ai.algorithms.grpo import (  # noqa: E402
    compute_grpo_surrogate_loss,
    compute_group_advantages,
    compute_sequence_log_ratio,
)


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


def test_sequence_log_ratio_uses_masked_geometric_mean() -> None:
    old = torch.zeros((2, 3))
    new = torch.log(torch.tensor([
        [2.0, 8.0, 32.0],
        [4.0, 4.0, 99.0],
    ]))
    masks = torch.tensor([
        [1.0, 1.0, 1.0],
        [1.0, 1.0, 0.0],
    ])

    seq = compute_sequence_log_ratio(new, old, masks)

    assert float(torch.exp(seq[0])) == pytest.approx(8.0, abs=1e-6)
    assert float(torch.exp(seq[1])) == pytest.approx(4.0, abs=1e-6)


def test_grpo_surrogate_sequence_mode_clips_once_per_trajectory() -> None:
    old = torch.zeros((2, 2))
    new = torch.log(torch.tensor([
        [1.2, 1.2],
        [3.0, 3.0],
    ]))
    advantages = torch.tensor([1.0, 1.0])

    loss, metrics = compute_grpo_surrogate_loss(
        new_log_probs=new,
        old_log_probs=old,
        advantages=advantages,
        ratio_mode="sequence",
        clip_range=0.2,
    )

    # First trajectory is on the upper boundary; second is clipped to 1.2.
    assert float(loss) == pytest.approx(-1.2, abs=1e-6)
    assert float(metrics["clip_fraction"]) == pytest.approx(0.5, abs=1e-6)


def test_grpo_surrogate_supports_dapo_asymmetric_clip() -> None:
    old = torch.zeros((1, 2))
    new = torch.log(torch.tensor([[1.0, 1.4]]))
    advantages = torch.tensor([1.0])

    loss, metrics = compute_grpo_surrogate_loss(
        new_log_probs=new,
        old_log_probs=old,
        advantages=advantages,
        clip_range_low=0.2,
        clip_range_high=0.5,
    )

    # 1.4 is allowed by the higher upper bound and should not be clipped.
    assert float(loss) == pytest.approx(-1.2, abs=1e-6)
    assert float(metrics["clip_fraction"]) == pytest.approx(0.0, abs=1e-6)


def test_grpo_surrogate_can_normalize_per_sequence() -> None:
    old = torch.zeros((2, 3))
    new = torch.zeros((2, 3))
    advantages = torch.tensor([1.0, 3.0])
    masks = torch.tensor([
        [1.0, 1.0, 1.0],
        [1.0, 0.0, 0.0],
    ])

    loss, _ = compute_grpo_surrogate_loss(
        new_log_probs=new,
        old_log_probs=old,
        advantages=advantages,
        masks=masks,
        loss_normalization="sequence",
    )

    assert float(loss) == pytest.approx(-2.0, abs=1e-6)
