# ADR-0001: Rust hot path + Go control plane + Python research plane

- **Status:** Accepted
- **Date:** 2025-11-01

## Context

Atlas-MARS is a market infrastructure platform plus an AI research stack,
targeting:

- Quant funds (low latency, performance profiling)
- Banks (audit, risk, maintainability)
- Crypto / Web3 firms (high concurrency, realtime, on-chain integration)
- AI research (PyTorch / RL / LLM ecosystem)

A technology choice has to satisfy all four. The candidates considered:

1. Pure Rust (all planes in Rust)
2. Pure Go (all planes in Go)
3. C++ + Python (classic sell-side approach)
4. Rust + Go + Python (selected)
5. Java + Python (large US-bank pattern)

## Decision

Use **Rust + Go + Python**, with strict hot/cold path separation:

- **Rust** for the hot path: market data ingest, order book, matching,
  risk, replay, model inference.
- **Go** for the control plane: REST/gRPC, dashboards, scheduling, audit,
  model registry.
- **Python** for research: RL training, game theory, LLM copilot, notebook
  analysis.

## Rationale

### Why not pure Rust

- Control plane and dashboard business logic changes frequently. Rust's
  compile times and lifetime cognitive load slow that iteration loop.
- HTTP/gRPC servers with many independent handlers map naturally onto Go's
  goroutine + context model.
- The PyTorch / RL / LLM ecosystem is overwhelmingly Python; bypassing it
  forces large amounts of reinvention.

### Why not pure Go

- Go's GC produces p99 jitter even on recent versions; under allocation
  pressure pauses reach several milliseconds.
- Go lacks zero-cost abstractions (interface dispatch is dynamic).
- Standard library SIMD / inline assembly support is limited.
- HFT industry experience: GC languages are not suited to microsecond-level
  hot paths.

### Why not C++ + Python

- C++ has no memory safety guarantees; use-after-free or data races in a
  trading system are direct financial loss.
- C++ build systems (CMake / Bazel) are painful and inconsistent across
  platforms.
- C++ dependency management is fragmented (vcpkg / conan / system packages
  coexisting).
- Rust matches C++ performance on most workloads and adds the borrow
  checker.

### Why three stacks rather than two

- Writing RL training in Rust means reimplementing PyTorch — a non-starter.
- Writing the control plane in Python means fighting the GIL for
  concurrency and accepting slower deployment.
- Splitting them and connecting via Protobuf / gRPC keeps each stack in its
  domain of strength.

## Consequences

### Positive

- Each layer uses the best-fit tooling, maximizing engineering throughput.
- Proto-defined contracts enforce clean boundaries.
- AI work reuses the entire PyTorch ecosystem instead of reinventing it.

### Negative

- Three languages raise the onboarding bar.
- Cross-language debugging is harder (mitigated by gRPC + trace IDs).
- Deployment images are larger (mitigated by Docker compose / multi-stage
  builds).
- Schema evolution has an explicit cost (proto compatibility rules must be
  followed).

## Related ADRs

- [ADR-0002: Event sourcing](0002-event-sourcing.md) — how the three stacks
  decouple through the event log.
- [ADR-0003: Fixed-point price representation](0003-fixed-point-price.md) —
  a concrete application of Rust's type system.

## References

- Jane Street HFT roles emphasize low-latency systems, network programming,
  hardware performance counters, CPU cache hierarchy, and kernel bypass.
- Citadel Securities emphasizes profiling, measuring, and reasoning about
  system behavior.
- Coinbase Exchange roles emphasize ultra-low latency, extreme throughput,
  24/7 reliability, SLO/SLI, safe deploys, and postmortems.
- Goldman Sachs / JP Morgan roles emphasize massively scalable systems,
  SDLC, CI/CD, and resiliency.
