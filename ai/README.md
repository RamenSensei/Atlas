# Atlas-MARS AI Research Plane

This package wraps the Rust matching engine (`order-gateway`) as a
Gymnasium environment and trains market-making / execution policies
using frontier (2023–2026) reinforcement learning methods, evaluated
against classical financial baselines.

## Module structure

```
ai/
├── rl_env/             # Gymnasium environment over the Rust gateway
│   ├── client.py       #   gRPC client
│   ├── observation.py  #   order-book feature engineering
│   ├── reward.py       #   multi-objective reward
│   └── gym_env.py      #   AtlasMarketEnv
├── algorithms/         # Frontier RL components (require torch)
│   ├── mamba_encoder.py        # Mamba selective state-space encoder
│   ├── flow_matching_policy.py # Flow Matching action policy
│   ├── grpo.py                 # Group Relative Policy Optimization
│   └── td_mpc2.py              # TD-MPC2 latent world model + MPC
├── baselines/          # Classical financial baselines
│   ├── avellaneda_stoikov.py   # AS 2008 market-making closed form
│   ├── deep_hedging.py         # Buehler-style deep hedging
│   ├── twap.py                 # time-weighted execution
│   └── vwap.py                 # volume-weighted execution
├── game_theory/        # Multi-agent solvers (PSRO, Deep CFR, mean field)
├── marl/               # PettingZoo multi-agent envs
├── llm_agents/         # LLM research copilot agents
├── rag/                # Retrieval-augmented generation
├── web3/               # AMM / MEV / batch-auction utilities
├── tournament/         # Cross-strategy tournament harness
├── training/           # Training entry scripts
├── eval/               # Metrics: IS, slippage, realized spread, Sharpe
├── notebooks/          # Jupytext .py notebooks
└── tests/              # pytest suite (torch-free where possible)
```

## Algorithms

| Component | Method | Reference |
|---|---|---|
| Observation encoder | Mamba SSM | Gu & Dao, *Mamba: Linear-Time Sequence Modeling with Selective State Spaces*, ICLR 2024 |
| Policy parameterisation | Flow Matching | Lipman et al., *Flow Matching for Generative Modeling*, ICLR 2023 |
| Optimiser | GRPO + GSPO/DAPO-style stability knobs | DeepSeek-AI, *DeepSeek-R1*, Jan 2025; Zheng et al., *GSPO*, 2025; Yu et al., *DAPO*, ICLR 2026 |
| Model-based (optional) | TD-MPC2 | Hansen et al., *TD-MPC2*, ICML 2024 |
| Meta-game solving | PSRO + OMD/QRE/AlphaRank diagnostics | Lanctot et al., *PSRO*, 2017; Omidshafiei et al., *AlphaRank*, 2019; Gemp et al., *Convex Markov Games*, ICML 2025 |

The Mamba encoder gives linear-time processing of long order-book histories.
Flow Matching learns a velocity field that produces actions in a small number
of ODE integration steps (1–10), suitable for latency-sensitive trading.
GRPO removes the critic network entirely and uses group-normalised
advantages, halving optimiser memory versus PPO. The implementation now
supports sequence-level likelihood ratios, asymmetric clipping and
sequence-normalised losses so long trading episodes can be trained with the
same stability ideas used in 2025-2026 RLVR systems.

The game-theory layer supports exact zero-sum LP Nash for small populations,
optimistic mirror descent for larger empirical games, logit/quantal response
for noisy general-sum tournaments, and AlphaRank-style evolutionary rankings
to expose persistent cycles that Nash-only summaries can hide.

## Baselines

- **Avellaneda–Stoikov (2008)** — closed-form market-making quotes; the
  reference any RL agent must beat to be worth deploying.
- **Deep Hedging (Buehler+, 2018/2024)** — neural hedging policy under
  transaction costs and liquidity constraints.
- **TWAP / VWAP** — execution baselines for comparing RL execution agents
  via implementation shortfall.

## Data flow

```
Rust order-gateway (gRPC)
    │ reset / step / book snapshot
    ▼
ai/rl_env/client.py        — gRPC client
    ▼
ai/rl_env/gym_env.py       — Gymnasium env
    │ obs:    (order book history, inventory, open orders, time)
    │ action: (bid_offset, ask_offset, bid_size, ask_size)
    │ reward: PnL_delta − λ_inv·inv² − λ_adv·adverse − λ_tc·tcost
    ▼
ai/algorithms/mamba_encoder.py     — encode obs history → latent z
    ▼
ai/algorithms/flow_matching_policy.py — sample action conditioned on z
    ▼
ai/algorithms/grpo.py              — group-relative policy update
```

## Quick start

```bash
# Install dependencies
uv sync

# Run torch-free unit tests
uv run pytest ai/tests/ -v

# Start the Rust gateway in another terminal
cargo run --release --bin order-gateway -- --addr 127.0.0.1:50051

# Train the market-making policy
uv run python -m ai.training.train_market_maker --episodes 100

# Compare RL agent against baselines
uv run python -m ai.eval.compare --agent flow_grpo --baselines as twap
```

## Key references

1. Gu A. & Dao T. *Mamba: Linear-Time Sequence Modeling with Selective State Spaces*. ICLR 2024.
2. Lipman Y. et al. *Flow Matching for Generative Modeling*. ICLR 2023.
3. DeepSeek-AI. *DeepSeek-R1: Incentivizing Reasoning Capability in LLMs*. arXiv:2501.12948.
4. Hansen N. et al. *TD-MPC2: Scalable, Robust World Models for Continuous Control*. ICML 2024.
5. Avellaneda M. & Stoikov S. *High-frequency trading in a limit order book*. Quantitative Finance, 2008.
6. Buehler H. et al. *Deep Hedging*. Quantitative Finance, 2019; 2024 update.
7. Chi C. et al. *Diffusion Policy: Visuomotor Policy Learning via Action Diffusion*. RSS 2023.
8. Zheng C. et al. *Group Sequence Policy Optimization*. arXiv:2507.18071.
9. Yu Q. et al. *Decoupled Clip and Dynamic Sampling Policy Optimization*. ICLR 2026.
10. Omidshafiei S. et al. *AlphaRank: Multi-Agent Evaluation by Evolution*. Scientific Reports, 2019.
11. Gemp I. et al. *Convex Markov Games: A New Frontier for Multi-Agent Reinforcement Learning*. ICML 2025.
