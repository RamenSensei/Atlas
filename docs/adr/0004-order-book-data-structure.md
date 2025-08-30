# ADR-0004: Order book data structures (four implementations)

- **Status:** Accepted
- **Date:** 2025-11-01

## Context

The order book is the central data structure in a trading system. Per
second, it may need to handle:

- 100k+ `apply_update` calls (snapshot deltas, cancels, fills)
- 1M+ `best_bid` / `best_ask` queries (every strategy tick)
- 1k+ depth(N) queries (dashboards, risk)

Different data structures make different tradeoffs on these operations. We
chose to ship **four** implementations behind a common trait and benchmark
them, rather than ship a single "winner."

## Candidate data structures

| Structure | `best_bid` | `apply_update` | Memory | Cache friendliness |
| --- | --- | --- | --- | --- |
| `BTreeMap<Price, Level>` | O(log n) | O(log n) | Medium | Medium |
| `Vec<Level>` keyed by tick | O(1)* | O(1) | High | High |
| `HashMap<Price, Level>` + `Heap<Price>` | O(log n) | O(log n) | Medium | Low |
| `Slab` + doubly-linked list (per-order) | O(1) | O(1) | High | Medium |

*Vec-by-tick still needs to scan to the first non-empty tick for
`best_bid`; this is accelerated with a bitset.

## Decision

Atlas-MARS ships **all four** implementations behind a unified `OrderBook`
trait and compares them with Criterion. One file per implementation:

```
crates/book-core/src/
├── lib.rs                  # OrderBook trait, BookUpdate enum, shared types
├── impls/
│   ├── mod.rs
│   ├── btree.rs            # BTreeMap implementation
│   ├── array_tick.rs       # Vec keyed by tick + bitset
│   ├── hashmap_heap.rs     # HashMap + Heap
│   └── slab_linked.rs      # Slab + linked list (per-order)
└── benches/                # Criterion benches
    ├── apply_update.rs
    ├── best_bid.rs
    └── deep_query.rs
```

## Rationale

### Why not just pick the fastest

1. **Comparative value.** Seeing the same interface implemented different
   ways, with measured deltas, is the clearest way to understand the
   tradeoffs.
2. **Workload-dependent winner.** There is no absolute best; the right
   answer depends on the workload:
   - Narrow price range (crypto): tick-indexed `Vec` wins decisively.
   - Wide price range (US equities, penny stocks $0.01–$10,000):
     `BTreeMap` is more robust.
   - Queue position required (per-order semantics): only `Slab` + linked
     list provides it.

### Implementation notes

#### A. `BTreeMap`

- Rust's standard B-tree; each node holds 11 entries by default.
- Non-contiguous memory (per-node allocation).
- Pros: trivially correct; insertion/deletion proven.
- Cons: traversing the top-N levels incurs many cache misses. Good
  starting point during development.

#### B. `Vec` by tick + bitset

- `Vec<Level>` of length `(price_max - price_min) / tick_size`.
- A bitset marks which ticks are non-empty.
- `best_bid` finds the highest set bit via `trailing_zeros` (single
  instruction).
- Pros: fully contiguous memory; extremely cache-friendly; O(1) queries.
- Cons: sparse price ranges waste memory (not a problem for crypto; can
  matter for equities).

#### C. `HashMap` + heap

- `HashMap<Price, Level>` for level data.
- `BinaryHeap<Reverse<Price>>` for ask prices (min-heap).
- Pros: in theory, fast inserts.
- Cons: poor cache locality (two independent allocations); lazy deletion
  needed for cancelled prices → in practice slower than the simpler
  options. Included as a **counter-example**.

#### D. `Slab` + doubly-linked list (per-order)

- Each order is a node; `Slab` provides O(1) indexed access in a single
  arena.
- Each price level holds a doubly-linked list head/tail.
- This is what real exchanges (NYSE, Nasdaq) use internally.
- Pros: provides queue position ("how many orders ahead of me"); O(1)
  cancel.
- Cons: implementation complexity; arena fragmentation must be controlled
  by `Slab`.

## Benchmark plan

```bash
cargo bench --bench apply_update    # sequential / random / boundary
cargo bench --bench best_bid        # high-frequency reads
cargo bench --bench deep_query      # depth(20), checksum
```

CI runs Criterion on every commit and surfaces regressions automatically.

## Consequences

### Positive

- Four implementations give a measurable answer to the "which is best"
  question for our workload.
- Subsequent phases can pick the production default based on benchmark
  results.

### Negative

- Maintenance overhead: four implementations, four sets of tests.
- Mitigated by the unified trait — corner-case tests are parameterized
  over implementations, so duplication is low.

## Related

- [ADR-0003: Fixed-point price](0003-fixed-point-price.md) — `Price` is
  shared across all four implementations.
- LMAX Disruptor — the classic statement of "mechanical sympathy."
- "Designing for Low Latency," Martin Thompson — LMAX architect's talk.
