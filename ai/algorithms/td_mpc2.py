"""TD-MPC2: model-based RL with latent-space planning.

References
----------
- Hansen, N., Su, H., & Wang, X. (2024). "TD-MPC2: Scalable, Robust World
  Models for Continuous Control". ICML 2024.
  https://arxiv.org/abs/2310.16828

Model-based RL improves sample efficiency 5–10x over model-free methods,
which matters in financial RL where real interaction data is scarce.

Architecture
------------
Five components:

1. ``encoder    h(s) -> z``        observation to latent
2. ``dynamics   d(z, a) -> z'``    latent transition
3. ``reward     r(z, a) -> r_hat`` latent reward
4. ``terminal   t(z) -> done?``    episode termination
5. ``Q(z, a)``                     value head for long-horizon bootstrap

Training jointly minimises consistency, reward and Bellman losses. At
inference, MPPI samples ``N`` action sequences in the latent model,
ranks them by ``Sum gamma^t r_hat_t + gamma^H Q(z_H, a_H)`` and executes
the first action of the best plan.

Simplifications relative to the paper: a single Q head (no ensemble),
MLP encoder/dynamics (no SimNorm), Gaussian MPPI with elite weighting.
"""

from __future__ import annotations

from dataclasses import dataclass, field

import torch
import torch.nn as nn
import torch.nn.functional as F


# =============================================================================
# Config
# =============================================================================


@dataclass
class TDMPC2Config:
    """Hyperparameters."""

    obs_dim: int = 50
    action_dim: int = 4
    latent_dim: int = 64
    hidden_dim: int = 128
    # MPC planning
    horizon: int = 5
    n_samples: int = 64
    n_iterations: int = 6
    temperature: float = 0.5
    n_elites: int = 8
    # Bellman discount
    gamma: float = 0.99
    # Target network EMA decay
    tau: float = 0.995


# =============================================================================
# Networks
# =============================================================================


class _MLP(nn.Module):
    """Plain MLP utility."""

    def __init__(self, in_dim: int, out_dim: int, hidden: int, n_layers: int = 2):
        super().__init__()
        layers = []
        d = in_dim
        for _ in range(n_layers):
            layers += [nn.Linear(d, hidden), nn.SiLU()]
            d = hidden
        layers += [nn.Linear(d, out_dim)]
        self.net = nn.Sequential(*layers)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.net(x)


class WorldModel(nn.Module):
    """Encoder + dynamics + reward + terminal heads."""

    def __init__(self, cfg: TDMPC2Config):
        super().__init__()
        self.cfg = cfg
        self.encoder = _MLP(cfg.obs_dim, cfg.latent_dim, cfg.hidden_dim, n_layers=2)
        self.dynamics = _MLP(
            cfg.latent_dim + cfg.action_dim, cfg.latent_dim, cfg.hidden_dim, n_layers=2
        )
        self.reward = _MLP(
            cfg.latent_dim + cfg.action_dim, 1, cfg.hidden_dim, n_layers=2
        )
        self.terminal = _MLP(cfg.latent_dim, 1, cfg.hidden_dim, n_layers=1)

    def encode(self, obs: torch.Tensor) -> torch.Tensor:
        """Encode an observation to a LayerNorm-stabilised latent."""
        return F.layer_norm(self.encoder(obs), normalized_shape=(self.cfg.latent_dim,))

    def step(self, z: torch.Tensor, a: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor]:
        """One-step latent transition. Returns ``(z_next, r_hat)``."""
        za = torch.cat([z, a], dim=-1)
        z_next = self.dynamics(za)
        z_next = F.layer_norm(z_next, normalized_shape=(self.cfg.latent_dim,))
        r_hat = self.reward(za).squeeze(-1)
        return z_next, r_hat


class QNet(nn.Module):
    """Q value head ``Q(z, a)``."""

    def __init__(self, cfg: TDMPC2Config):
        super().__init__()
        self.net = _MLP(
            cfg.latent_dim + cfg.action_dim, 1, cfg.hidden_dim, n_layers=2
        )

    def forward(self, z: torch.Tensor, a: torch.Tensor) -> torch.Tensor:
        return self.net(torch.cat([z, a], dim=-1)).squeeze(-1)


# =============================================================================
# TDMPC2Agent
# =============================================================================


class TDMPC2Agent(nn.Module):
    """World model + Q function + MPPI planner.

    API
    ---
    - ``act(obs)``  : return the MPPI-planned action.
    - ``world_model_loss(...)`` : compute the joint training loss.
    - ``update_target()`` : EMA update of the target Q.
    """

    def __init__(self, cfg: TDMPC2Config | None = None):
        super().__init__()
        self.cfg = cfg or TDMPC2Config()
        self.world = WorldModel(self.cfg)
        self.q_online = QNet(self.cfg)
        self.q_target = QNet(self.cfg)
        self.q_target.load_state_dict(self.q_online.state_dict())
        for p in self.q_target.parameters():
            p.requires_grad = False

    @torch.no_grad()
    def act(self, obs: torch.Tensor) -> torch.Tensor:
        """Plan in latent space with MPPI and return the next action.

        Parameters
        ----------
        obs : torch.Tensor, shape (obs_dim,)

        Returns
        -------
        torch.Tensor, shape (action_dim,)

        Notes
        -----
        Iteratively refines a Gaussian over horizon-length action
        sequences: sample ``N`` plans, rollout in the latent model, score
        with ``sum gamma^t r_hat_t + gamma^H Q(z_H, a_H)``, take the top
        elites, and re-estimate the Gaussian by softmax-weighted moments.
        """
        cfg = self.cfg
        device = obs.device
        z = self.world.encode(obs.unsqueeze(0))  # (1, latent)

        mu = torch.zeros(cfg.horizon, cfg.action_dim, device=device)
        sigma = torch.ones(cfg.horizon, cfg.action_dim, device=device)

        for _ in range(cfg.n_iterations):
            noise = torch.randn(cfg.n_samples, cfg.horizon, cfg.action_dim, device=device)
            plans = mu.unsqueeze(0) + sigma.unsqueeze(0) * noise  # (N, H, A)
            plans = plans.clamp(-1.0, 1.0)

            G = torch.zeros(cfg.n_samples, device=device)
            z_curr = z.expand(cfg.n_samples, -1)
            for t in range(cfg.horizon):
                a_t = plans[:, t]
                z_curr, r_t = self.world.step(z_curr, a_t)
                G = G + (cfg.gamma**t) * r_t
            last_q = self.q_target(z_curr, plans[:, -1])
            G = G + (cfg.gamma**cfg.horizon) * last_q

            elite_idx = torch.topk(G, cfg.n_elites).indices
            elite_plans = plans[elite_idx]
            elite_G = G[elite_idx]
            weights = F.softmax(elite_G / cfg.temperature, dim=0)
            mu = (weights.view(-1, 1, 1) * elite_plans).sum(dim=0)
            sigma = torch.sqrt(
                (weights.view(-1, 1, 1) * (elite_plans - mu.unsqueeze(0)).pow(2)).sum(dim=0)
                + 1e-6
            )

        return mu[0]

    def world_model_loss(
        self,
        obs: torch.Tensor,         # (B, T+1, obs_dim)
        actions: torch.Tensor,     # (B, T, action_dim)
        rewards: torch.Tensor,     # (B, T)
        masks: torch.Tensor,       # (B, T)
    ) -> tuple[torch.Tensor, dict[str, float]]:
        """Joint consistency + reward + Q loss over a multi-step rollout.

        - consistency: ``|| z'_pred - h(s_next) ||^2``
        - reward:      ``|| r_pred - r_true ||^2``
        - Q:           Bellman residual with a target network.
        """
        cfg = self.cfg
        B, T1, _ = obs.shape
        T = T1 - 1

        with torch.no_grad():
            z_targets = self.world.encode(obs.reshape(B * T1, -1)).reshape(B, T1, -1)

        z_pred = self.world.encode(obs[:, 0])
        loss_consistency = torch.zeros((), device=obs.device)
        loss_reward = torch.zeros((), device=obs.device)
        loss_q = torch.zeros((), device=obs.device)

        for t in range(T):
            a_t = actions[:, t]
            r_t = rewards[:, t]
            m_t = masks[:, t]

            z_next_pred, r_hat = self.world.step(z_pred, a_t)
            z_next_true = z_targets[:, t + 1]

            loss_consistency = loss_consistency + (
                ((z_next_pred - z_next_true).pow(2) * m_t.unsqueeze(-1)).mean()
            )
            loss_reward = loss_reward + ((r_hat - r_t).pow(2) * m_t).mean()

            q_pred = self.q_online(z_pred, a_t)
            with torch.no_grad():
                # Approximation: skip the planner and bootstrap Q with the
                # same action; cheaper and adequate for joint training.
                q_next = self.q_target(z_next_true, a_t)  # noqa
                q_target = r_t + cfg.gamma * q_next * m_t
            loss_q = loss_q + ((q_pred - q_target).pow(2) * m_t).mean()

            z_pred = z_next_pred

        loss_consistency = loss_consistency / max(T, 1)
        loss_reward = loss_reward / max(T, 1)
        loss_q = loss_q / max(T, 1)
        total = loss_consistency + loss_reward + loss_q

        return total, {
            "loss_consistency": float(loss_consistency.detach()),
            "loss_reward": float(loss_reward.detach()),
            "loss_q": float(loss_q.detach()),
            "loss_total": float(total.detach()),
        }

    def update_target(self) -> None:
        """EMA update of the target Q network."""
        tau = self.cfg.tau
        for p_t, p in zip(self.q_target.parameters(), self.q_online.parameters(), strict=True):
            p_t.data.mul_(tau).add_(p.data, alpha=1 - tau)
