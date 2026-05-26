# Atlas-MARS

> **Market Architecture for Research & Simulation** — a polyglot, AI-native
> trading platform spanning low-latency matching, deterministic replay,
> reinforcement-learning research, multi-agent game theory, LLM-assisted
> analysis, and on-chain DeFi/MEV simulation.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Rust](https://img.shields.io/badge/rust-1.79%2B-orange)](rust-toolchain.toml)
[![Go](https://img.shields.io/badge/go-1.22%2B-00ADD8)](services/control-plane/go.mod)
[![Python](https://img.shields.io/badge/python-3.11%2B-3776AB)](pyproject.toml)

Atlas-MARS is a research and engineering testbed for modern electronic-market
infrastructure. The hot path is implemented in Rust for predictable latency,
the control plane in Go for ergonomic service tooling, and the research layer
in Python where the ML/RL ecosystem lives.

---

## Highlights

### Trading core (Rust)

- **Order book** — three interchangeable implementations (BTreeMap, dense
  array of ticks, hash+heap) sharing a single trait and verified for
  cross-implementation equivalence via property tests
- **Matching engine** — price–time priority, limit/market/IOC/FOK/post-only
  orders, partial fills, self-trade prevention
- **Risk engine** — seven configurable pre-trade rules with severity ordering
  and a global kill switch
- **Replay engine** — append-only event log with deterministic backtest
  driver and bit-for-bit reproducibility
- **Market data** — live Coinbase WebSocket `level2_batch` consumer with
  snapshot recovery, sequence-gap detection, heartbeat, and backoff
- **FIX 4.4 (subset)** — tag/value codec, session FSM, and integration tests
- **Observability** — Prometheus metrics, `tracing` structured logs
- **Persistence** — Postgres audit log (`sqlx`) and ClickHouse time-series
  writer (`MergeTree` + TTL)

### Control plane (Go)

- `order-gateway` Rust gRPC server fronting the matching/risk engines
- `control-plane` Go HTTP/gRPC aggregator + `atlasctl` CLI — also the
  single API origin the web UI talks to (proxies AMM / Web3 / committee
  requests to `ai-gateway`)
- `ai-gateway` Python FastAPI service exposing the research layer over
  HTTP/JSON (AMM, MEV simulation, regret matching, LLM committee, RAG)
- `llm-gateway` Go LLM proxy with token-bucket rate limiting, audit ring
  buffer, and a human-approval queue for high-risk actions

### Web UI (TypeScript)

- `ui/` is a Vite + React 18 + TypeScript SPA wired to the control plane
- Pure neutral palette (no purple, no rainbow); Tailwind + Radix
  primitives; recharts for time series
- Dashboard and Trading expose quant microstructure views: mid, microprice,
  spread bps, top-of-book imbalance, feed event rate, and L2 depth curves
- Trading includes a live L2 execution planner with sweep VWAP, expected
  slippage, participation, risk flags, and child-order schedules
- Trading includes a multi-coin Quant Ops console for BTC, ETH, SOL, XRP,
  DOGE, and LINK: Coinbase REST candles, fallback derived data, beta/correlation,
  callback-at-risk, optimizer target weights, and rebalance tickets
- Game theory includes dynamic quant research curves from live L2, cross-asset
  proxy, synthetic stress, and replay-shock sources, centered on callback /
  drawdown events and RL guard behavior
- 9 pages cover the whole platform: Dashboard, Trading, Risk, Replay,
  AMM playground, MEV lab, Game theory, LLM Copilot, About

### Research layer (Python)

- **Frontier RL** — Mamba selective state-space encoder, Flow Matching
  policy, GRPO (group-relative advantage, no critic), TD-MPC2 (latent world
  model + MPPI planner)
- **Baselines** — TWAP, VWAP, Avellaneda–Stoikov closed-form market maker,
  Deep Hedging v2 (CARA utility + transaction cost)
- **Game theory** — PSRO with LP-solved meta-Nash, tabular and neural CFR,
  mean-field market-making equilibrium, regret matching validated against an
  LP exact-solution oracle
- **LLM Research Copilot** — four-agent committee (microstructure analyst,
  risk officer, skeptic red-team, experiment manager) with Anthropic
  tool-calling and a TF-IDF/cosine RAG retriever
- **Web3** — Uniswap V2 CPMM, V3 concentrated liquidity (tick-based virtual
  reserves), LP-position impermanent-loss tracking, chain-aware gas model,
  CEX–DEX arbitrage agent, sandwich-attack simulator, CoW-Swap-style batch
  auction with uniform clearing price

---

## Architecture

```
                                ┌────────────────────────────┐
                                │  atlasctl (Go CLI)         │
                                └─────────────┬──────────────┘
                                              │ HTTP/JSON
                                              ▼
   ┌──────────────────┐   gRPC      ┌────────────────────────┐
   │ Python RL / AI   │ ──────────► │ control-plane (Go)     │
   │ (gym env client) │             │   * REST API           │
   └─────────┬────────┘             │   * Prometheus metrics │
             │                      └────────────┬───────────┘
             │ gRPC                              │ gRPC
             ▼                                   ▼
   ┌─────────────────────────────────────────────────────────┐
   │   order-gateway (Rust)                                  │
   │     matching-engine  ◄──  risk-engine                   │
   │           │                                             │
   │           ▼                                             │
   │     replay log (append-only event store)                │
   └─────────────┬────────────────────────────┬──────────────┘
                 │                            │
                 ▼                            ▼
        ┌────────────────┐           ┌────────────────────┐
        │  Postgres      │           │  ClickHouse        │
        │  (audit log)   │           │  (time-series)     │
        └────────────────┘           └────────────────────┘
```

Hot-path latency targets live in Rust (`crates/`). Control-plane work that
tolerates millisecond latencies lives in Go (`services/`). Research that
relies on the Python ML ecosystem lives in `ai/` and connects back through
the gRPC contract in `proto/`.

---

## Repository layout

```
atlas-mars/
├── crates/                 # Rust workspace (hot path + protocols)
│   ├── core-types/         # fixed-point Price/Qty, ids, symbols, time
│   ├── book-core/          # three order-book implementations
│   ├── market-data/        # Coinbase WS + synthetic source
│   ├── matching-engine/    # price-time priority, IOC/FOK/post-only, STP
│   ├── risk-engine/        # 7 pre-trade rules + kill switch
│   ├── replay-engine/      # deterministic event-sourced replay
│   ├── fix-lite/           # FIX 4.4 codec + session FSM
│   ├── atlas-pb/           # generated protobuf bindings
│   ├── observability/      # Prometheus exporter + tracing
│   ├── persistence/        # Postgres audit log, ClickHouse writer
│   ├── amm-sim/            # Uniswap V2 / V3, LP, gas
│   └── latency-model/      # latency-distribution injection
├── services/               # Standalone binaries
│   ├── order-gateway/      # Rust gRPC server
│   ├── control-plane/      # Go HTTP/gRPC aggregator + atlasctl CLI
│   ├── ai-gateway/         # Python FastAPI: AMM/MEV/games/LLM/RAG
│   └── llm-gateway/        # Go LLM proxy + approval queue
├── ui/                     # Vite + React + TypeScript SPA
│   └── src/{pages,components,lib}/
├── ai/                     # Python research layer
│   ├── rl_env/             # Gymnasium environment + observation/reward
│   ├── algorithms/         # Mamba / GRPO / Flow Matching / TD-MPC2
│   ├── baselines/          # TWAP / VWAP / Avellaneda-Stoikov / Deep Hedging
│   ├── game_theory/        # PSRO / Deep CFR / Mean-Field / Regret Matching
│   ├── llm_agents/         # 4-agent committee + tool calling
│   ├── rag/                # TF-IDF vector store
│   ├── web3/               # CPMM / arbitrage / MEV / batch auction
│   └── tests/              # pytest suite
├── proto/                  # Protobuf contracts (atlas/v1)
├── docs/                   # Architecture overview + ADRs + API contract
├── scripts/                # dev-up.sh / dev-down.sh
└── deploy/                 # Docker compose, Prometheus, Grafana provisioning
```

---

## Quickstart

### Prerequisites

- Rust toolchain (see `rust-toolchain.toml`)
- Go ≥ 1.22
- Python ≥ 3.11 (`uv` recommended)
- Docker / Docker Compose for the infrastructure stack

### Build and test

```bash
# Build the Rust workspace
cargo build --release

# Run the full Rust test suite (unit + integration + property tests)
cargo test --workspace

# Run Python tests
uv venv --python 3.11 .venv
.venv/bin/pip install -e '.[dev]'
.venv/bin/pytest ai/tests -v

# Build Go binaries
make go-build
```

### Run the local stack

```bash
# One-shot: starts order-gateway + ai-gateway + control-plane + Vite UI
make dev
# UI:           http://localhost:5173
# control plane http://localhost:9091
# ai gateway    http://localhost:9095

# Market data defaults to a deterministic synthetic BTC-USD feed for repeatable
# local tests. Use Coinbase Exchange level2_batch when you want a live public feed.
ORDER_GATEWAY_MARKET_DATA_SOURCE=coinbase make dev

# Stop everything
make dev-stop
```

Individually:

```bash
# Start Postgres, ClickHouse, Prometheus, and Grafana
make compose-up

# Start the Rust order gateway
cargo run --release --bin order-gateway -- \
  --addr 127.0.0.1:50051 --metrics-addr 127.0.0.1:9092 \
  --market-data-source synthetic

# Start the ai-gateway
make ai-gateway-run

# Start the Go control plane (also serves the built UI from ui/dist)
./bin/atlas-control-plane --addr=:9091 \
  --gateway=127.0.0.1:50051 \
  --ai-gateway-url=http://127.0.0.1:9095 \
  --ui-dist=./ui/dist

# Submit orders via the CLI
./bin/atlasctl place --side sell --price 100 --qty 5
./bin/atlasctl book
```

### Run the LLM gateway

```bash
ANTHROPIC_API_KEY=... ./bin/atlas-llm-gateway --addr=:9094
```

---

## Design principles

1. **Hot / cold path separation.** Rust owns work that must complete in
   microseconds to milliseconds. Go owns work in the millisecond-to-second
   range. Python owns research workloads where iteration speed dominates.
   See [ADR-0001](docs/adr/0001-rust-hot-path-go-control-plane.md).
2. **Event sourcing as the source of truth.** Every state mutation is
   written to an append-only log, enabling deterministic replay and bit-for
   -bit reproducible backtests. See
   [ADR-0002](docs/adr/0002-event-sourcing.md).
3. **Fixed-point arithmetic for prices.** Prices and quantities are
   represented as scaled `i64` values, never as floats. See
   [ADR-0003](docs/adr/0003-fixed-point-price.md).
4. **Measure before you reason.** Multiple order-book implementations are
   benchmarked with Criterion and checked for equivalence rather than picked
   based on intuition. See
   [ADR-0004](docs/adr/0004-order-book-data-structure.md).
5. **Property tests for invariants.** Mathematical invariants (constant-
   product `K` non-decreasing under fees, quantity conservation, no-crossed-
   book, Nash exploitability ≈ 0, cross-implementation checksums) are
   exercised with `proptest` / `hypothesis`.
6. **LLMs never trade directly.** The LLM committee produces structured
   hypotheses, reports, and experiment configurations; any high-risk action
   passes through a human-approval queue.

---

## Testing

| Language          | Count |
|-------------------|-------|
| Rust              |  233  |
| Python (pure)     |  103  |
| Python (live e2e) |    3  |
| Go                |    6  |
| **Total**         |**345**|

Plus Criterion benchmarks, `proptest`/`hypothesis` property tests, and
cross-implementation equivalence tests that pin three order-book backends
to the same checksum under randomized event sequences.

---

## Contributing

Contributions are welcome. Please:

1. Open an issue describing the change before significant work.
2. Run `cargo fmt`, `cargo clippy --workspace -- -D warnings`, and
   `cargo test --workspace`.
3. For Python changes, run `ruff format`, `ruff check`, and `pytest ai/tests`.
4. Add or update tests covering the change.
5. Update relevant ADRs in `docs/adr/` for architectural decisions.

By contributing you agree that your contributions are dual-licensed under
MIT and Apache-2.0.

---

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <https://opensource.org/license/mit/>)

at your option.

---

## Selected references

- Avellaneda & Stoikov, 2008. *High-frequency trading in a limit order book.*
- Hart & Mas-Colell, 2000. *Adaptive procedure leading to correlated equilibrium.*
- Zinkevich et al., 2007. *Counterfactual regret minimization.*
- Lanctot et al., 2017. *PSRO: a unified game-theoretic approach.*
- Brown et al., 2019. *Deep counterfactual regret minimization.*
- Buehler et al., 2018 / 2024. *Deep Hedging.*
- Lipman et al., 2023. *Flow Matching for generative modeling.*
- Chi et al., 2023. *Diffusion Policy.*
- Gu & Dao, 2024. *Mamba: linear-time sequence modeling.*
- Hansen et al., 2024. *TD-MPC2.*
- DeepSeek-AI, 2025. *DeepSeek-R1 / GRPO.*
- Adams et al., 2020 / 2021. *Uniswap V2 / V3.*
- Daian et al., 2019. *Flash Boys 2.0 (MEV).*
- Gnosis, 2023+. *CoW Swap batch auctions.*
