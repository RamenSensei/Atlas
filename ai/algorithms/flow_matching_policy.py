"""Flow Matching policy (Lipman et al., 2023).

This module implements a Flow Matching policy suitable for use with
GRPO-style RL training over continuous action spaces.

References
----------
- Lipman, Y., Chen, R. T. Q., Ben-Hamu, H., Nickel, M., & Le, M. (2023).
  "Flow Matching for Generative Modeling". ICLR 2023.
  https://arxiv.org/abs/2210.02747
- Black, K. et al. (2024). "pi0: A Vision-Language-Action Flow Model for
  General Robot Control".

Flow Matching learns a velocity field ``v_theta(x, t)`` that transports
samples from a simple base distribution (Gaussian noise) to the data
distribution. Compared with diffusion policies it has a simpler training
loss and admits 1–10 step ODE inference, which matters for latency-
sensitive trading.

For RL, Flow Matching does not have a closed-form ``log pi(a|s)``. We
follow the standard simplification in the RL literature (Janner & Chi
2022; Wang & Hunt 2023) and treat the policy as a deterministic decoder
of an injected Gaussian noise, so that ``log_prob`` reduces to the
Gaussian density of that noise.
"""

from __future__ import annotations

from dataclasses import dataclass

import torch
import torch.nn as nn
import torch.nn.functional as F


# =============================================================================
# Config
# =============================================================================


@dataclass
class FlowMatchingConfig:
    """Hyperparameters for :class:`FlowMatchingPolicy`."""

    action_dim: int = 4
    condition_dim: int = 64        # typically the Mamba encoder output dim
    hidden_dim: int = 128
    n_steps_inference: int = 4     # Euler ODE steps at inference time
    noise_sigma: float = 0.1       # noise std used for the log_prob surrogate
    sigma_min: float = 1e-4        # ODE start time, avoids t=0 singularity


# =============================================================================
# Velocity network
# =============================================================================


class VelocityNet(nn.Module):
    """Velocity field ``v_theta(x, t, cond)``.

    Inputs
    ------
    x : (B, action_dim)
    t : (B, 1), values in [0, 1]
    cond : (B, condition_dim), e.g. Mamba encoder output

    Output
    ------
    v : (B, action_dim)

    Time is encoded as ``(sin(2 pi t), cos(2 pi t))`` Fourier features
    and concatenated with ``x`` and ``cond`` before the MLP trunk.
    """

    def __init__(self, cfg: FlowMatchingConfig):
        super().__init__()
        in_dim = cfg.action_dim + 2 + cfg.condition_dim
        h = cfg.hidden_dim
        self.net = nn.Sequential(
            nn.Linear(in_dim, h),
            nn.SiLU(),
            nn.Linear(h, h),
            nn.SiLU(),
            nn.Linear(h, h),
            nn.SiLU(),
            nn.Linear(h, cfg.action_dim),
        )

    def forward(
        self, x: torch.Tensor, t: torch.Tensor, cond: torch.Tensor
    ) -> torch.Tensor:
        t_emb = torch.cat([torch.sin(2 * torch.pi * t), torch.cos(2 * torch.pi * t)], dim=-1)
        h = torch.cat([x, t_emb, cond], dim=-1)
        return self.net(h)


# =============================================================================
# FlowMatchingPolicy: act + log_prob interface
# =============================================================================


class FlowMatchingPolicy(nn.Module):
    """Flow Matching policy with an RL-friendly ``(action, log_prob)`` interface."""

    def __init__(self, cfg: FlowMatchingConfig | None = None):
        super().__init__()
        self.cfg = cfg or FlowMatchingConfig()
        self.velocity = VelocityNet(self.cfg)

    def sample(self, cond: torch.Tensor, n_steps: int | None = None) -> torch.Tensor:
        """Sample an action by integrating the velocity field from noise.

        Uses Euler steps ``x_{k+1} = x_k + dt * v_theta(x_k, t_k, cond)``.

        Parameters
        ----------
        cond : (B, condition_dim)
        n_steps : int, optional
            Number of Euler steps; defaults to ``cfg.n_steps_inference``.

        Returns
        -------
        action : (B, action_dim)
        """
        n_steps = n_steps or self.cfg.n_steps_inference
        B = cond.shape[0]
        device = cond.device

        x = torch.randn(B, self.cfg.action_dim, device=device)

        t_grid = torch.linspace(self.cfg.sigma_min, 1.0, n_steps + 1, device=device)

        for k in range(n_steps):
            t_k = t_grid[k]
            dt = t_grid[k + 1] - t_grid[k]
            t_in = t_k.expand(B, 1)
            v = self.velocity(x, t_in, cond)
            x = x + dt * v

        return x

    def forward(self, cond: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
        """Sample an action and return an approximate ``log_prob``.

        The exact log-density would require the instantaneous
        change-of-variables formula. We approximate by treating the
        sampler as a near-identity decoder of Gaussian noise ``z`` so
        that ``log p(a) ~= log N(z; 0, sigma^2 I)``.

        Parameters
        ----------
        cond : (B, condition_dim)

        Returns
        -------
        action : (B, action_dim)
        log_prob : (B,)
        """
        B = cond.shape[0]
        device = cond.device
        sigma = self.cfg.noise_sigma

        z = torch.randn(B, self.cfg.action_dim, device=device) * sigma
        x = z

        t_grid = torch.linspace(self.cfg.sigma_min, 1.0, self.cfg.n_steps_inference + 1, device=device)
        for k in range(self.cfg.n_steps_inference):
            t_k = t_grid[k]
            dt = t_grid[k + 1] - t_grid[k]
            t_in = t_k.expand(B, 1)
            v = self.velocity(x, t_in, cond)
            x = x + dt * v

        d = self.cfg.action_dim
        log_prob = -0.5 * (z / sigma).pow(2).sum(dim=-1) - 0.5 * d * torch.log(
            torch.tensor(2.0 * torch.pi * sigma * sigma, device=device)
        )
        return x, log_prob


# =============================================================================
# Supervised pre-training (optional)
# =============================================================================


class FlowMatchingTrainer:
    """Supervised trainer for imitation pre-training.

    Useful for warm-starting a Flow Matching policy from a baseline (e.g.
    Avellaneda-Stoikov) before RL fine-tuning.
    """

    def __init__(self, policy: FlowMatchingPolicy, optimizer: torch.optim.Optimizer):
        self.policy = policy
        self.optimizer = optimizer

    def train_step(self, cond: torch.Tensor, action_target: torch.Tensor) -> float:
        """Run one Flow Matching training step.

        The loss is

        .. math::

            L = \\| v_\\theta(x_t, t, c) - (x_1 - x_0) \\|^2

        where ``x_0 ~ N(0, I)``, ``x_1 = action_target``,
        ``x_t = (1 - t) x_0 + t x_1`` and ``t ~ U[0, 1]``.

        Parameters
        ----------
        cond : (B, condition_dim)
        action_target : (B, action_dim)

        Returns
        -------
        float
            Scalar loss value.
        """
        B = cond.shape[0]
        device = cond.device
        x0 = torch.randn_like(action_target)
        x1 = action_target
        t = torch.rand(B, 1, device=device)

        x_t = (1 - t) * x0 + t * x1
        u_target = x1 - x0
        v_pred = self.policy.velocity(x_t, t, cond)
        loss = F.mse_loss(v_pred, u_target)

        self.optimizer.zero_grad()
        loss.backward()
        self.optimizer.step()
        return float(loss.detach())
