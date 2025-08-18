# Atlas-MARS Architecture

## Contents

1. [Overview](#1-overview)
2. [Hot/Cold Path Split](#2-hotcold-path-split)
3. [Three-Stack Rationale: Rust, Go, Python](#3-three-stack-rationale-rust-go-python)
4. [Data Flow](#4-data-flow)
5. [Module Map](#5-module-map)
6. [Key Abstractions: Traits, Protocols, Events](#6-key-abstractions-traits-protocols-events)
7. [Observability](#7-observability)
8. [Reliability](#8-reliability)

---

## 1. Overview

Atlas-MARS is a market infrastructure platform that connects "what the market
is doing right now" to "what I want to do" with low latency, full auditability,
and deterministic replay. The system is responsible for answering questions
such as:

| Question | Component |
| -------- | --------- |
| What is the current best bid / best ask on BTC? | **Order book** |
| Is this order legal under my risk limits? | **Risk engine** |
| Where is the order matched? | **Matching engine** / **Order gateway** |
| What filled, at what price, and what's left? | **Execution reports** |
| Why was that order rejected one hour ago? | **Audit log + event replay** |
| How would this strategy have done on 2024-03-15? | **Historical replay + backtest** |

The interesting design questions — timing, protocols, memory layout — are
about how these components connect. Those choices determine the system's
end-to-end latency, throughput, and reliability characteristics.

---

## 2. Hot/Cold Path Split

### 2.1 Definitions

**Hot path.** The code paths every market event and every order must traverse.
Latency is measured in microseconds; trimming a microsecond is worthwhile.

**Cold path.** Code that runs out of band: configuration management, dashboard
queries, report generation, cron jobs. Second-level latency is acceptable.

### 2.2 Why they differ in kind

| Dimension | Hot path | Cold path |
| --- | --- | --- |
| Call frequency | 100k–1M / second | 1–100 / second |
| Single-call latency | µs to a few ms | tens of ms to seconds |
| Key metric | p99 / p999 / tail | throughput / SLA |
| Memory allocation | Zero-alloc or fixed arena | Free allocation |
| Error handling | Fast-fail / circuit breaker | Retry / degrade / alert |
| Concurrency model | Lock-free, SPSC, pinned threads | Standard thread pool / async |
| Language needs | No GC, predictable layout, SIMD | Developer velocity, ecosystem |

### 2.3 Why we must separate them

If hot and cold path run inside the same process, language, and execution
model, four problems compound:

1. **GC jitter** leaks into latency-sensitive paths. Even Go 1.21+ STW is
   sub-millisecond, but under allocation pressure p99 can spike to 5–10 ms.
2. **Lock contention** spreads. A dashboard query that touches a shared
   cache line stalls the hot path's CPU cache.
3. **Operational coupling.** Restarting the dashboard means restarting the
   matching engine.
4. **Blast radius.** A dashboard bug that crashes the process takes the
   matcher down with it.

### 2.4 The Atlas-MARS split

```
┌──────────────┐ ┌──────────────┐ ┌──────────────┐
│ Hot (Rust)   │ │ Control (Go) │ │ Research (Py)│
├──────────────┤ ├──────────────┤ ├──────────────┤
│ Order book   │ │ REST/gRPC    │ │ RL training  │
│ Matching     │ │ Dashboard    │ │ LLM copilot  │
│ Risk checks  │ │ Scheduling   │ │ Experiments  │
│ Event log    │ │ Audit store  │ │ Reports      │
└──────┬───────┘ └──────┬───────┘ └──────┬───────┘
       │                │                 │
       └─── gRPC + shared event bus + proto-defined contracts ───┘
```

**Contracts are the only seam.** All cross-plane communication goes through
the schemas defined in `proto/atlas/*.proto`. The boundary is enforced, so
internal changes on one side cannot leak into another.

---

## 3. Three-Stack Rationale: Rust, Go, Python

### 3.1 Rust on the hot path

- **vs C/C++.** Rust's ownership model eliminates use-after-free and data
  races at compile time, at zero runtime cost. C++ build systems and
  dependency management remain a tax we don't need to pay.
- **vs Go.** Go's STW pauses are non-zero and unpredictable under
  allocation pressure. Interface dispatch is unavoidable; SIMD support is
  limited. The HFT community's accumulated wisdom is that GC languages are
  the wrong tool for microsecond-level hot paths.
- **What Rust gives us:** monomorphization or trait-object dispatch on
  demand, `unsafe` for hand-tuned pointer arithmetic and SIMD,
  `#[repr(C)]` / `#[repr(align(64))]` for cache-line-aware layout, mature
  async runtime, and crates like `tokio`, `serde`, `criterion`.

### 3.2 Go on the control plane

- **vs Rust.** For HTTP/gRPC servers holding many short-lived connections,
  Rust's async + lifetimes carry a heavy cognitive load. Iteration speed
  matters more than peak performance here.
- **What Go gives us:** lightweight goroutines (2 KB starting stack),
  channel + select for natural concurrent composition, `context.Context`
  for cancellation and timeout propagation, a mature standard library
  (`net/http`, `database/sql`, `testing`), fast compiles, single-binary
  deployment.

### 3.3 Python on the research plane

- The PyTorch / RLlib / PettingZoo / HuggingFace ecosystem is Python-first;
  reimplementing it elsewhere is wasted effort.
- Jupyter is the de-facto interface for data analysis.
- Research iteration speed dominates runtime speed.
- Integration with Rust:
  - **Simple:** Python calls Rust services over gRPC.
  - **Performant:** PyO3 compiles a Rust crate into a Python C extension
    for native, zero-copy calls.
  - **Batch:** Python emits experiment configs → Go scheduler queues them
    → Rust runs the replay → results flow back.

---

## 4. Data Flow

```
[Coinbase WS] ─────────┐
[Binance WS]  ─────────┼─→ market-data adapter ─→ MarketEvent stream
[ITCH replay] ─────────┘                            (Rust crate)
                                                     │
                                                     ▼
                                       ┌─────────────────────────┐
                                       │  Order book reconstruct │ ← book-core
                                       └──────────┬──────────────┘
                                                  │ snapshot + l2 update
                                                  ▼
                                       ┌─────────────────────────┐
                                       │  Strategy sandbox       │
                                       │  (RL policy / baseline) │
                                       └──────────┬──────────────┘
                                                  │ OrderIntent
                                                  ▼
                                       ┌─────────────────────────┐
                                       │  Pre-trade risk engine  │ ← risk-engine
                                       └──────────┬──────────────┘
                                                  │ approved Order
                                                  ▼
                                       ┌─────────────────────────┐
                                       │  Execution gateway      │ ← (FIX-lite)
                                       │  (local match or venue) │
                                       └──────────┬──────────────┘
                                                  │ Fill / Reject
                                                  ▼
                                       ┌─────────────────────────┐
                                       │  Position & PnL engine  │
                                       └──────────┬──────────────┘
                                                  │
                                                  ▼
                                              event log ───→ Replay / Audit / Analytics
```

Three invariants hold across the pipeline:

1. **Monotonic clock.** Every `MarketEvent` carries `seq: u64`. Downstream
   consumers detect gaps and trigger snapshot rebuilds.
2. **Immutable events.** State changes are first written as an immutable
   event, then applied to memory. Recovery is `replay(event_log)`.
3. **Deterministic replay.** The same event log plus the same strategy
   config produces an identical sequence of fills.

---

## 5. Module Map

(Per-crate responsibilities are documented in each `lib.rs` header and in
focused topic docs under `docs/`.)

| Module | Language | Responsibility | Input | Output |
| --- | --- | --- | --- | --- |
| `core-types` | Rust | Shared types (Price/Qty/Symbol/OrderId) | — | — |
| `book-core` | Rust | Order book data structures + 4 comparative impls | MarketEvent | BookSnapshot |
| `market-data` | Rust | Market data ingest + normalization | WS / binary feed | MarketEvent stream |
| `matching-engine` | Rust | Price-time priority matching | Order | Fill, BookChange |
| `risk-engine` | Rust + Go | Pre/post-trade rules | Order, Position | Approval/Reject |
| `replay-engine` | Rust | Deterministic replay + time control | Event log | Replayed stream |
| `fix-lite` | Rust | FIX TagValue protocol (subset) | bytes / struct | struct / bytes |
| `amm-sim` | Rust | AMM (Uniswap-like) simulator | Swap | Reserves update |
| `latency-model` | Rust | Injected simulated latency (network/exchange) | Event | DelayedEvent |
| `control-plane` | Go | REST / gRPC / WS / admin | HTTP / gRPC | JSON / Proto |
| `experiment-scheduler` | Go | RL experiment orchestration | ExperimentConfig | Job status |
| `model-registry` | Go | Model / strategy metadata | Model card | Registry record |
| `audit-service` | Go | Audit log API | Audit event | Queryable record |
| `llm-gateway` | Go | LLM API routing + rate limiting | LLM request | LLM response |
| `dashboard-api` | Go | Dashboard backend | UI query | Aggregated data |
| `rl_env` | Python | Gym / PettingZoo wrappers | Rust kernel | Python obs/action |
| `training` | Python | PPO / SAC / DQN | Env + policy | Trained model |
| `game_theory` | Python | PSRO / CFR / payoff matrix | Policy pool | Equilibrium |
| `llm_agents` | Python | Research copilot | Natural language | Experiment / report |

---

## 6. Key Abstractions: Traits, Protocols, Events

### 6.1 Rust traits

The core hot-path traits are:

```rust
// Order book: all four implementations satisfy this interface.
pub trait OrderBook {
    fn best_bid(&self) -> Option<(Price, Qty)>;
    fn best_ask(&self) -> Option<(Price, Qty)>;
    fn apply_update(&mut self, update: BookUpdate);
    fn checksum(&self) -> u64;
    // ... see crates/book-core/src/lib.rs
}

// Market data source: uniform across venues.
#[async_trait]
pub trait MarketDataSource {
    async fn next_event(&mut self) -> Option<MarketEvent>;
}

// Risk rule: pluggable.
pub trait RiskRule {
    fn check(&self, ctx: &RiskContext, order: &Order) -> RiskCheckResult;
}
```

### 6.2 Protobuf as the cross-language contract

`proto/atlas/*.proto` is the shared "interface language" of the three stacks.
Anything that crosses a process boundary must be defined here first.

```proto
service ControlPlane {
  rpc PlaceOrder(OrderRequest) returns (OrderResponse);
  rpc SubscribeBook(SubscribeRequest) returns (stream BookSnapshot);
  rpc RunReplay(ReplayJob) returns (stream ReplayProgress);
}
```

### 6.3 Event sourcing

Every state change is first written as an immutable event to an append-only
log, then applied to in-memory state. The benefits:

- **Crash recovery.** Replaying the event log rebuilds state.
- **Audit.** Regulators asking "what was the account state at 2024-03-15
  14:23:01?" are answered by taking the nearest snapshot and replaying.
- **Debugging.** Production bugs reproduce locally by replaying the relevant
  slice of the log.
- **Backtesting.** Strategies can "time-travel" to any historical moment.

Event types and invariants are documented in [ADR-0002](adr/0002-event-sourcing.md).

---

## 7. Observability

> "You can't optimize what you can't measure."

Three granularities, each with a different purpose:

| Tool | Frequency | Purpose |
| --- | --- | --- |
| Prometheus metrics | Per-second aggregation | Dashboards / SLO alerts |
| Tracing spans | Per-request | Cross-service trace (find slow paths) |
| Event log | Per event | Full audit / replay / debugging |

The hot path does not use tracing spans (allocation + atomics are too
expensive); it relies on preallocated histograms only. The cold path is
fully traced.

---

## 8. Reliability

### 8.1 Idempotency

Every order request carries a `client_order_id` (analogous to FIX tag 11).
The server deduplicates on `(client_id, client_order_id)`, so clients can
retry safely without double-submitting orders.

### 8.2 Sequencing + snapshots

- Every market data message carries a `seq`.
- Gap detection: pause the stream → request a fresh snapshot → apply →
  resume.
- Messages superseded by the snapshot are discarded.

### 8.3 Fault injection

The `chaos/` directory provides:

- Random latency injection (network jitter)
- Random disconnects (WebSocket heartbeat timeout)
- Price discontinuities (instantaneous venue divergence)
- CPU spikes (noisy-neighbor simulation)

Every injected fault must be handled gracefully without producing inconsistent
state.

---

## Further reading

- [ADR-0001: Rust hot path + Go control plane + Python research](adr/0001-rust-hot-path-go-control-plane.md)
- [ADR-0002: Event sourcing](adr/0002-event-sourcing.md)
- [ADR-0003: Fixed-point price representation](adr/0003-fixed-point-price.md)
- [ADR-0004: Order book data structures](adr/0004-order-book-data-structure.md)
