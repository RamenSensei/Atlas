"""Deep Hedging baseline (Buehler 2018 / 2024 update).

References
----------
- Buehler, H., Gonon, L., Teichmann, J., & Wood, B. (2018). "Deep
  Hedging". NeurIPS workshop; Quantitative Finance, 2019.
- 2024 update extends the framework to rough volatility, explicit
  transaction costs and liquidity constraints.

Black-Scholes hedging assumes continuous-time frictionless markets,
geometric Brownian motion, zero transaction cost and infinite
liquidity. Deep Hedging trains a neural policy directly under the real
constraints (discrete time, transaction costs, liquidity caps), making
it a strong reference for inventory unwinding.

Objective
---------
Given a short option position ``-C(S_T)`` and an underlying ``S`` with
proportional transaction cost ``c(dh) = kappa |dh| S``, the terminal
wealth is

    W_T = -C(S_T) + sum_t h_t (S_{t+1} - S_t) - sum_t c(dh_t)

A neural policy ``h_t = pi_theta(S_t, h_{t-1}, t, features)`` is trained
to maximise CARA utility ``E[U(W_T)]`` with
``U(x) = -exp(-gamma x) / gamma``.

This implementation provides a simplified hedger that drives an initial
inventory toward zero under GBM simulation; it is suitable as a
reference for RL inventory-unwinding behaviour.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F


# =============================================================================
# Config
# =============================================================================


@dataclass
class DeepHedgingConfig:
    """Deep Hedging hyperparameters."""

    hidden_dim: int = 64
    n_layers: int = 3
    gamma: float = 1.0          # CARA risk aversion
    tcost_rate: float = 0.0005  # 5 bps proportional cost
    horizon: int = 50
    initial_inventory: float = 1.0
    target_inventory: float = 0.0


# =============================================================================
# Policy network
# =============================================================================


class _DHPolicy(nn.Module):
    """Hedging policy ``pi_theta(features) -> target inventory``."""

    def __init__(self, cfg: DeepHedgingConfig, feature_dim: int = 5):
        super().__init__()
        layers = []
        d = feature_dim
        for _ in range(cfg.n_layers):
            layers += [nn.Linear(d, cfg.hidden_dim), nn.SiLU()]
            d = cfg.hidden_dim
        layers += [nn.Linear(d, 1)]
        self.net = nn.Sequential(*layers)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return self.net(x).squeeze(-1)


# =============================================================================
# DeepHedgingAgent
# =============================================================================


class DeepHedgingAgent:
    """Deep Hedging baseline agent.

    Usage
    -----
    1. ``agent.train_on_simulated_paths(n_paths=10000)``
    2. ``agent.act(features)`` to obtain the target inventory.
    """

    def __init__(self, cfg: DeepHedgingConfig | None = None, feature_dim: int = 5):
        self.cfg = cfg or DeepHedgingConfig()
        self.policy = _DHPolicy(self.cfg, feature_dim=feature_dim)
        self.optimizer = torch.optim.Adam(self.policy.parameters(), lr=1e-3)
        self.feature_dim = feature_dim

    def train_on_simulated_paths(
        self, n_paths: int = 1000, n_epochs: int = 10, mu: float = 0.0, sigma: float = 0.02
    ) -> list[float]:
        """Train on simulated GBM paths under CARA utility.

        Returns the mean loss per epoch. Uses a single-factor GBM; the
        original paper supports more complex dynamics (e.g. rough vol).
        """
        cfg = self.cfg
        losses = []

        for epoch in range(n_epochs):
            # Simulate n_paths GBM trajectories.
            dt = 1.0 / cfg.horizon
            S = torch.ones(n_paths, cfg.horizon + 1)
            for t in range(cfg.horizon):
                z = torch.randn(n_paths)
                S[:, t + 1] = S[:, t] * torch.exp(
                    (mu - 0.5 * sigma**2) * dt + sigma * np.sqrt(dt) * z
                )

            h = torch.full((n_paths,), cfg.initial_inventory)
            W = torch.zeros(n_paths)
            tcost_sum = torch.zeros(n_paths)

            for t in range(cfg.horizon):
                # Features: (S_t, h_t, t/T, 1-t/T, 1).
                feat = torch.stack(
                    [
                        S[:, t],
                        h,
                        torch.full((n_paths,), t / cfg.horizon),
                        torch.full((n_paths,), 1.0 - t / cfg.horizon),
                        torch.ones(n_paths),
                    ],
                    dim=-1,
                )
                h_new = self.policy(feat).clamp(-cfg.initial_inventory * 2, cfg.initial_inventory * 2)
                dh = h_new - h
                tc = cfg.tcost_rate * S[:, t] * dh.abs()
                tcost_sum = tcost_sum + tc
                dS = S[:, t + 1] - S[:, t]
                W = W + h * dS - tc
                h = h_new

            # Force-close any residual inventory at terminal.
            W = W - cfg.tcost_rate * S[:, -1] * h.abs()

            # CARA loss: -E[U(W)] = E[exp(-gamma W)] / gamma.
            loss = torch.exp(-cfg.gamma * W).mean() / cfg.gamma

            self.optimizer.zero_grad()
            loss.backward()
            self.optimizer.step()
            losses.append(float(loss.detach()))

        return losses

    @torch.no_grad()
    def act(self, features: np.ndarray) -> float:
        """Return the target inventory.

        Parameters
        ----------
        features : (feature_dim,) ndarray
            ``(price, inventory, t/T, 1-t/T, 1)``.
        """
        ft = torch.tensor(features, dtype=torch.float32).unsqueeze(0)
        h_target = self.policy(ft).squeeze().item()
        return float(h_target)
