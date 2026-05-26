"""Group Relative Policy Optimization (DeepSeek-R1, 2025).

References
----------
- DeepSeek-AI (2025). "DeepSeek-R1: Incentivizing Reasoning Capability in
  LLMs via Reinforcement Learning". arXiv:2501.12948.
- The GRPO objective itself was introduced earlier in the DeepSeekMath
  technical report (2024).
- Zheng et al. (2025). "Group Sequence Policy Optimization". arXiv:2507.18071.
- Yu et al. (2026). "Decoupled Clip and Dynamic Sampling Policy Optimization".
  ICLR 2026.

GRPO drops the critic / value network used in PPO. For each starting
state it samples ``G`` trajectories, computes the per-trajectory returns
``R_i`` and uses the group-normalised quantity
``A_i = (R_i - mean(R)) / (std(R) + eps)`` as the advantage in a
PPO-style clipped surrogate. This roughly halves optimiser memory and
removes the difficulty of fitting a value network on noisy reward
signals — both attractive properties for financial RL.

Objective implemented here::

    r_t(theta) = pi_theta(a_t|s_t) / pi_theta_old(a_t|s_t)
    L_surr = E[ min(r_t A_t, clip(r_t, 1-eps, 1+eps) A_t) ]
    L_KL   = beta * KL[pi_theta || pi_ref]
    L_GRPO = -L_surr + L_KL

The advantage is constant across all timesteps of a trajectory: this is
the per-trajectory variant used in the R1 paper and is sufficient for
RL trading episodes (~200 steps).

The implementation also exposes GSPO-style sequence likelihood ratios and
DAPO-style asymmetric clipping. They are opt-in through ``GRPOConfig`` so older
token-level GRPO experiments remain exactly reproducible.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, Iterable, Literal

import torch
import torch.nn as nn
import torch.nn.functional as F


# =============================================================================
# Config
# =============================================================================


@dataclass
class GRPOConfig:
    """GRPO hyperparameters."""

    # PPO-style clip range (epsilon in the paper).
    clip_range: float = 0.2
    # DAPO-style asymmetric clipping. When unset, both fall back to clip_range.
    clip_range_low: float | None = None
    clip_range_high: float | None = None
    # "token" keeps the original GRPO/PPO ratio. "sequence" uses a
    # GSPO-style geometric mean likelihood ratio for the whole trajectory.
    ratio_mode: Literal["token", "sequence"] = "token"
    # "token" weights every valid step equally. "sequence" gives every
    # trajectory equal weight regardless of episode length.
    loss_normalization: Literal["token", "sequence"] = "token"
    # KL penalty coefficient (beta in the paper; R1 uses 0.001 - 0.04).
    kl_coef: float = 0.04
    use_kl: bool = True
    # Number of trajectories sampled per starting state.
    group_size: int = 8
    # Epsilon for advantage normalisation.
    eps: float = 1e-8
    max_grad_norm: float = 1.0
    # PPO-style multi-epoch sample reuse.
    update_epochs: int = 4


# =============================================================================
# Core: group-normalised advantage
# =============================================================================


def compute_group_advantages(rewards: torch.Tensor, eps: float = 1e-8) -> torch.Tensor:
    """Compute GRPO group-relative advantages.

    Parameters
    ----------
    rewards : torch.Tensor, shape (G,)
        Total returns from ``G`` trajectories sharing a starting state.
    eps : float
        Stabiliser added to the denominator.

    Returns
    -------
    torch.Tensor, shape (G,)
        ``A_i = (R_i - mean(R)) / (std(R) + eps)``. Subtracting the mean
        acts as an implicit baseline; dividing by the standard deviation
        keeps the advantage scale independent of reward magnitude.
    """
    if rewards.numel() < 2:
        # Advantage is identically zero with a single trajectory.
        return torch.zeros_like(rewards)
    mu = rewards.mean()
    sigma = rewards.std(unbiased=False)
    return (rewards - mu) / (sigma + eps)


def compute_sequence_log_ratio(
    new_log_probs: torch.Tensor,
    old_log_probs: torch.Tensor,
    masks: torch.Tensor | None = None,
) -> torch.Tensor:
    """Compute a GSPO-style trajectory likelihood ratio in log space.

    Token-level GRPO clips ``exp(new_log_prob_t - old_log_prob_t)`` at each
    timestep. Sequence-level optimisation instead clips a single geometric
    mean ratio per trajectory, which is less sensitive to isolated low-
    probability tokens or transient action-density spikes.
    """
    if masks is None:
        masks = torch.ones_like(old_log_probs)
    log_delta = (new_log_probs - old_log_probs) * masks
    lengths = masks.sum(dim=1).clamp_min(1.0)
    return log_delta.sum(dim=1) / lengths


def compute_grpo_surrogate_loss(
    *,
    new_log_probs: torch.Tensor,
    old_log_probs: torch.Tensor,
    advantages: torch.Tensor,
    masks: torch.Tensor | None = None,
    clip_range: float = 0.2,
    clip_range_low: float | None = None,
    clip_range_high: float | None = None,
    ratio_mode: Literal["token", "sequence"] = "token",
    loss_normalization: Literal["token", "sequence"] = "token",
) -> tuple[torch.Tensor, dict[str, torch.Tensor]]:
    """PPO/GRPO clipped surrogate with 2025-era stability variants.

    ``ratio_mode="sequence"`` implements the sequence-level ratio popularised
    by GSPO. ``clip_range_low`` / ``clip_range_high`` provide DAPO-style
    decoupled clipping while preserving the old symmetric ``clip_range``
    default. ``loss_normalization="sequence"`` avoids overweighting longer
    episodes in variable-length rollouts.
    """
    if masks is None:
        masks = torch.ones_like(old_log_probs)
    if ratio_mode not in {"token", "sequence"}:
        raise ValueError(f"unknown ratio_mode: {ratio_mode}")
    if loss_normalization not in {"token", "sequence"}:
        raise ValueError(f"unknown loss_normalization: {loss_normalization}")

    low = clip_range if clip_range_low is None else clip_range_low
    high = clip_range if clip_range_high is None else clip_range_high
    lower = 1.0 - low
    upper = 1.0 + high

    if advantages.ndim == 1:
        adv_per_t = advantages.unsqueeze(1).expand_as(old_log_probs)
    else:
        adv_per_t = advantages

    token_log_ratio = new_log_probs - old_log_probs
    if ratio_mode == "sequence":
        seq_log_ratio = compute_sequence_log_ratio(new_log_probs, old_log_probs, masks)
        ratio = torch.exp(seq_log_ratio).unsqueeze(1).expand_as(old_log_probs)
        approx_kl = (-seq_log_ratio).mean()
    else:
        ratio = torch.exp(token_log_ratio)
        approx_kl = (-(token_log_ratio) * masks).sum() / masks.sum().clamp_min(1.0)

    clipped_ratio = torch.clamp(ratio, lower, upper)
    surr1 = ratio * adv_per_t
    surr2 = clipped_ratio * adv_per_t
    clipped_objective = torch.min(surr1, surr2) * masks

    if loss_normalization == "sequence":
        lengths = masks.sum(dim=1).clamp_min(1.0)
        loss_clip = -(clipped_objective.sum(dim=1) / lengths).mean()
    else:
        loss_clip = -clipped_objective.sum() / masks.sum().clamp_min(1.0)

    clip_fraction = ((ratio < lower) | (ratio > upper)).float()
    clip_fraction = (clip_fraction * masks).sum() / masks.sum().clamp_min(1.0)

    return loss_clip, {
        "clip_fraction": clip_fraction,
        "approx_kl": approx_kl,
        "ratio_mean": (ratio * masks).sum() / masks.sum().clamp_min(1.0),
    }


# =============================================================================
# GRPOTrainer
# =============================================================================


class GRPOTrainer:
    """Minimal GRPO trainer.

    The caller supplies an ``actor`` module whose ``forward(obs)`` returns
    either ``(mean, log_std)`` for continuous actions or logits for a
    discrete action space. The training loop is:

    1. Roll out ``G`` trajectories and collect
       ``(obs, action, old_log_prob, reward)``.
    2. Compute ``advantage = group_normalize(rewards)``.
    3. For ``K`` epochs, recompute ``new_log_prob`` and update the actor
       with the clipped surrogate plus an optional reference-policy KL.
    """

    def __init__(
        self,
        actor: nn.Module,
        optimizer: torch.optim.Optimizer,
        cfg: GRPOConfig | None = None,
        ref_actor: nn.Module | None = None,
    ):
        self.actor = actor
        self.optimizer = optimizer
        self.cfg = cfg or GRPOConfig()
        # Frozen reference network (e.g. snapshot of the previous actor)
        # used for the optional KL penalty.
        self.ref_actor = ref_actor

    def update(
        self,
        observations: torch.Tensor,       # (G, T, obs_dim)
        actions: torch.Tensor,            # (G, T, action_dim) for continuous
        old_log_probs: torch.Tensor,      # (G, T)
        rewards: torch.Tensor,            # (G,) per-trajectory return
        masks: torch.Tensor | None = None,  # (G, T), 1 = valid step
    ) -> dict[str, float]:
        """Run one GRPO update over a group of trajectories.

        Returns
        -------
        dict[str, float]
            Loss components (``loss_clip``, ``loss_kl``, ``loss_total``)
            plus advantage and reward summary statistics.
        """
        cfg = self.cfg
        G, T = old_log_probs.shape
        if masks is None:
            masks = torch.ones_like(old_log_probs)

        advantages = compute_group_advantages(rewards, eps=cfg.eps)  # (G,)
        metrics_acc: dict[str, float] = {
            "loss_clip": 0.0,
            "loss_kl": 0.0,
            "loss_total": 0.0,
            "clip_fraction": 0.0,
            "approx_kl": 0.0,
            "ratio_mean": 0.0,
        }
        for _ in range(cfg.update_epochs):
            new_log_probs, kl = self._log_prob_and_kl(observations, actions)

            loss_clip, surrogate_metrics = compute_grpo_surrogate_loss(
                new_log_probs=new_log_probs,
                old_log_probs=old_log_probs,
                advantages=advantages,
                masks=masks,
                clip_range=cfg.clip_range,
                clip_range_low=cfg.clip_range_low,
                clip_range_high=cfg.clip_range_high,
                ratio_mode=cfg.ratio_mode,
                loss_normalization=cfg.loss_normalization,
            )

            loss_kl = (kl * masks).sum() / masks.sum().clamp_min(1.0) if cfg.use_kl else torch.zeros_like(loss_clip)
            loss = loss_clip + cfg.kl_coef * loss_kl

            self.optimizer.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(self.actor.parameters(), cfg.max_grad_norm)
            self.optimizer.step()

            metrics_acc["loss_clip"] += float(loss_clip.detach())
            metrics_acc["loss_kl"] += float(loss_kl.detach())
            metrics_acc["loss_total"] += float(loss.detach())
            metrics_acc["clip_fraction"] += float(surrogate_metrics["clip_fraction"].detach())
            metrics_acc["approx_kl"] += float(surrogate_metrics["approx_kl"].detach())
            metrics_acc["ratio_mean"] += float(surrogate_metrics["ratio_mean"].detach())

        for k in metrics_acc:
            metrics_acc[k] /= cfg.update_epochs
        metrics_acc["advantage_mean"] = float(advantages.mean())
        metrics_acc["advantage_std"] = float(advantages.std(unbiased=False))
        metrics_acc["reward_mean"] = float(rewards.mean())
        return metrics_acc

    def _log_prob_and_kl(
        self, obs: torch.Tensor, actions: torch.Tensor
    ) -> tuple[torch.Tensor, torch.Tensor]:
        """Default ``log_prob`` / KL for a Gaussian or Categorical actor.

        Continuous actors are expected to return ``(mean, log_std)`` from
        ``actor(obs)``; discrete actors should return logits. Subclasses
        may override this to support custom action distributions.
        """
        out = self.actor(obs)
        if isinstance(out, tuple) and len(out) == 2:
            mean, log_std = out
            std = log_std.exp()
            dist = torch.distributions.Normal(mean, std)
            # Independent across the action dimensions.
            log_prob = dist.log_prob(actions).sum(dim=-1)
        else:
            logits = out
            dist = torch.distributions.Categorical(logits=logits)
            log_prob = dist.log_prob(actions.long().squeeze(-1))

        if self.ref_actor is not None and self.cfg.use_kl:
            with torch.no_grad():
                ref_out = self.ref_actor(obs)
            if isinstance(ref_out, tuple):
                ref_mean, ref_log_std = ref_out
                ref_std = ref_log_std.exp()
                ref_dist = torch.distributions.Normal(ref_mean, ref_std)
                kl = torch.distributions.kl.kl_divergence(dist, ref_dist).sum(dim=-1)
            else:
                ref_dist = torch.distributions.Categorical(logits=ref_out)
                kl = torch.distributions.kl.kl_divergence(dist, ref_dist)
        else:
            kl = torch.zeros_like(log_prob)

        return log_prob, kl


# =============================================================================
# Rollout helper
# =============================================================================


def rollout_n_episodes(
    env_factory: Callable[[], "object"],
    policy: Callable[[torch.Tensor], tuple[torch.Tensor, torch.Tensor]],
    n_episodes: int,
    max_steps: int,
    obs_history_len: int = 32,
    device: str = "cpu",
) -> dict[str, torch.Tensor]:
    """Roll out ``n_episodes`` trajectories and return GRPO-shaped tensors.

    The ``policy`` callable receives an observation window of shape
    ``(1, history_len, feature_dim)`` and must return
    ``(action, log_prob)``.

    Returns
    -------
    dict
        Keys: ``observations`` (G, T, history_len, feature_dim),
        ``actions`` (G, T, action_dim), ``log_probs`` (G, T),
        ``rewards`` (G,), ``masks`` (G, T).
    """
    import numpy as np

    obs_list, action_list, lp_list, mask_list, reward_list = [], [], [], [], []

    for _ in range(n_episodes):
        env = env_factory()
        obs, _ = env.reset()
        history: list[np.ndarray] = []
        ep_obs, ep_act, ep_lp, ep_mask = [], [], [], []
        total_reward = 0.0

        for t in range(max_steps):
            history.append(obs)
            if len(history) > obs_history_len:
                history.pop(0)
            window = np.stack(list(history) + [obs] * (obs_history_len - len(history)))[:obs_history_len]
            obs_tensor = torch.tensor(window, dtype=torch.float32, device=device).unsqueeze(0)
            action_tensor, lp_tensor = policy(obs_tensor)

            action_np = action_tensor.squeeze(0).detach().cpu().numpy()
            obs, reward, terminated, truncated, _ = env.step(action_np)
            total_reward += float(reward)

            ep_obs.append(window)
            ep_act.append(action_tensor.squeeze(0))
            ep_lp.append(lp_tensor.squeeze(0))
            ep_mask.append(1.0)

            if terminated or truncated:
                break

        # Pad to ``max_steps``.
        T = max_steps
        while len(ep_obs) < T:
            ep_obs.append(window)
            ep_act.append(torch.zeros_like(ep_act[0]))
            ep_lp.append(torch.zeros_like(ep_lp[0]))
            ep_mask.append(0.0)

        obs_list.append(torch.tensor(np.stack(ep_obs), dtype=torch.float32))
        action_list.append(torch.stack(ep_act))
        lp_list.append(torch.stack(ep_lp))
        mask_list.append(torch.tensor(ep_mask, dtype=torch.float32))
        reward_list.append(total_reward)

        env.close()

    return {
        "observations": torch.stack(obs_list),
        "actions": torch.stack(action_list),
        "log_probs": torch.stack(lp_list),
        "rewards": torch.tensor(reward_list, dtype=torch.float32),
        "masks": torch.stack(mask_list),
    }


def _placeholder_iterable() -> Iterable[int]:  # pragma: no cover
    return range(0)
