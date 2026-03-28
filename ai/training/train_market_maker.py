"""Train a market-making policy with Mamba + Flow Matching + GRPO.

Wires together:

1. :class:`AtlasMarketEnv` — Gymnasium env over the Rust gateway.
2. :class:`MambaEncoder` — SSM observation encoder.
3. :class:`FlowMatchingPolicy` — velocity-field action policy.
4. :class:`GRPOTrainer` — group-relative policy optimisation.

Usage
-----
::

    uv run python -m ai.training.train_market_maker \\
        --gateway 127.0.0.1:50051 \\
        --episodes 20 \\
        --group-size 4 \\
        --device cpu

A running Rust ``order-gateway`` is required::

    cargo run --release --bin order-gateway -- --addr 127.0.0.1:50051

The defaults use a small CPU model for end-to-end smoke testing; real
training requires a GPU, a larger model and tens of thousands of
episodes.
"""

from __future__ import annotations

import argparse
import sys
from dataclasses import dataclass

try:
    import torch
    import torch.nn as nn
    _HAS_TORCH = True
except ImportError:
    _HAS_TORCH = False


def _check_torch() -> None:
    if not _HAS_TORCH:
        print("error: torch not installed. Run: uv pip install torch", file=sys.stderr)
        sys.exit(1)


@dataclass
class TrainConfig:
    gateway_addr: str = "127.0.0.1:50051"
    symbol: str = "BTC-USD"
    episodes: int = 20
    group_size: int = 4
    obs_history_len: int = 16
    max_steps_per_episode: int = 100
    lr: float = 3e-4
    device: str = "cpu"
    seed: int = 42


# =============================================================================
# Policy: Mamba encoder + Flow Matching head
# =============================================================================


def _build_policy(obs_dim: int, action_dim: int, history_len: int, device: str):
    """Build the combined Mamba encoder + Flow Matching head."""
    from ai.algorithms.flow_matching_policy import (
        FlowMatchingConfig,
        FlowMatchingPolicy,
    )
    from ai.algorithms.mamba_encoder import MambaEncoder

    encoder = MambaEncoder(
        input_dim=obs_dim,
        d_model=32,
        d_state=8,
        n_layers=2,
        expand=2,
    ).to(device)

    flow_cfg = FlowMatchingConfig(
        action_dim=action_dim,
        condition_dim=32,
        hidden_dim=64,
        n_steps_inference=4,
        noise_sigma=0.2,
    )
    policy = FlowMatchingPolicy(flow_cfg).to(device)

    class _Combined(nn.Module):
        def __init__(self, enc, pol):
            super().__init__()
            self.enc = enc
            self.pol = pol

        def forward(self, obs_history):
            """Map ``(B, L, obs_dim)`` to ``(action, log_prob)``."""
            z = self.enc(obs_history)
            return self.pol(z)

    return _Combined(encoder, policy)


# =============================================================================
# Main loop
# =============================================================================


def main() -> int:
    _check_torch()

    parser = argparse.ArgumentParser()
    parser.add_argument("--gateway", default="127.0.0.1:50051")
    parser.add_argument("--symbol", default="BTC-USD")
    parser.add_argument("--episodes", type=int, default=20)
    parser.add_argument("--group-size", type=int, default=4)
    parser.add_argument("--max-steps", type=int, default=100)
    parser.add_argument("--device", default="cpu")
    parser.add_argument("--lr", type=float, default=3e-4)
    args = parser.parse_args()

    from ai.algorithms.grpo import GRPOConfig, GRPOTrainer, rollout_n_episodes
    from ai.rl_env.gym_env import AtlasMarketEnv, EnvConfig

    device = args.device

    # === 1. Env factory ===
    def make_env():
        return AtlasMarketEnv(
            EnvConfig(
                gateway_addr=args.gateway,
                symbol=args.symbol,
                episode_steps=args.max_steps,
            )
        )

    # === 2. Policy ===
    # Probe one env to read the observation / action dimensions.
    probe = make_env()
    obs_dim = probe.observation_space.shape[0]
    action_dim = probe.action_space.shape[0]
    probe.close()

    history_len = 16
    actor = _build_policy(obs_dim, action_dim, history_len, device)

    # === 3. Optimizer ===
    optimizer = torch.optim.Adam(actor.parameters(), lr=args.lr)

    # === 4. GRPO trainer ===
    grpo_cfg = GRPOConfig(
        clip_range=0.2,
        kl_coef=0.0,        # KL disabled without a reference actor
        group_size=args.group_size,
        update_epochs=2,
    )
    trainer = GRPOTrainer(actor, optimizer, grpo_cfg, ref_actor=None)

    # === 5. Training loop ===
    for ep in range(args.episodes):
        data = rollout_n_episodes(
            env_factory=make_env,
            policy=lambda obs: actor(obs),  # noqa: B023
            n_episodes=args.group_size,
            max_steps=args.max_steps,
            obs_history_len=history_len,
            device=device,
        )
        # The actor consumes (B, L, obs_dim) but GRPOTrainer.update wants
        # (G, T, obs_dim). For this minimal trainer we collapse to the
        # last observation window of each trajectory.
        obs_g = data["observations"][:, -1]  # (G, L, obs_dim)
        actions_g = data["actions"]
        log_probs_g = data["log_probs"]
        rewards_g = data["rewards"]
        masks_g = data["masks"]

        T = actions_g.shape[1]
        obs_expanded = obs_g.unsqueeze(1).expand(-1, T, -1, -1)  # (G, T, L, obs_dim)

        metrics = _grpo_step_simplified(actor, optimizer, obs_g, actions_g, log_probs_g, rewards_g, masks_g, grpo_cfg)

        print(
            f"[ep {ep+1}/{args.episodes}]"
            f" reward_mean={float(rewards_g.mean()):.3f}"
            f" reward_std={float(rewards_g.std()):.3f}"
            f" adv_mean={metrics['advantage_mean']:.3f}"
            f" loss={metrics['loss_total']:.4f}"
        )

    return 0


def _grpo_step_simplified(actor, optimizer, obs_g, actions_g, log_probs_g, rewards_g, masks_g, cfg):
    """Minimal GRPO update using episode-level surrogate.

    Treats the trajectory as a single conditioning context: one new
    forward pass produces ``log_prob_new`` for the whole episode and the
    PPO-style clipped surrogate is applied against the episode-level
    group-normalised advantage. A full implementation re-evaluates the
    actor at every timestep; this simplified loop is intended as a
    runnable end-to-end example.
    """
    from ai.algorithms.grpo import compute_group_advantages

    adv = compute_group_advantages(rewards_g)

    actions_new, log_prob_new = actor(obs_g)
    # Use the t=0 old log_prob as a surrogate for the trajectory's
    # importance ratio.
    ratio = torch.exp(log_prob_new - log_probs_g[:, 0])
    surr1 = ratio * adv
    surr2 = torch.clamp(ratio, 1 - cfg.clip_range, 1 + cfg.clip_range) * adv
    loss = -torch.min(surr1, surr2).mean()

    optimizer.zero_grad()
    loss.backward()
    torch.nn.utils.clip_grad_norm_(actor.parameters(), 1.0)
    optimizer.step()

    return {
        "loss_total": float(loss.detach()),
        "advantage_mean": float(adv.mean()),
        "advantage_std": float(adv.std()),
        "reward_mean": float(rewards_g.mean()),
    }


if __name__ == "__main__":
    sys.exit(main())
