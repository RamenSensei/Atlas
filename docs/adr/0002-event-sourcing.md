# ADR-0002: Event sourcing

- **Status:** Accepted
- **Date:** 2025-11-01

## Context

The matching engine, risk engine, and order gateway all manage state. We
need a uniform discipline for how state is mutated.

Candidates:

1. **Direct mutation.** Each operation mutates in-memory structures.
2. **CRUD + database.** Every change becomes an immediate `UPDATE`.
3. **Event sourcing.** Every change is first appended to an immutable event
   log, then applied to memory.

## Decision

Adopt **event sourcing**:

```
Command ──→ Domain logic ──→ Event (immutable, append-only) ──→ State update
                                       │
                                       └──→ Event bus / audit log / replay
```

Concrete rules:

- Any operation that mutates state must first produce an event, then apply
  it to memory.
- Events are immutable and time-ordered, appended to a log (locally a
  binary file; later Kafka / NATS).
- The current in-memory state is always reproducible by
  `replay(events_from_genesis)`.
- Snapshots are an optimization: periodically dump current state and replay
  only from the most recent snapshot forward.

## Rationale

### Auditability

Regulators ask for "the state of every account at 2024-03-15 14:23:01."

- Under CRUD, `UPDATE` overwrites history; satisfying the request requires
  dual-writes to an audit table.
- Under event sourcing, the event log *is* the audit trail.

### Crash recovery

- CRUD: rely on database consistency and backups.
- Event sourcing: replay the event log (the WAL pattern).

### Bug reproduction

When a production bug cannot be reproduced locally, copy the relevant
window of the event log and replay it. Reproduction is 100% reliable.

### Time-travel backtesting

A strategy can run against any historical moment by replaying the log up
to the target timestamp.

### Decoupling

Different consumers (matching, risk, PnL, reporting) read the same event
stream without depending on each other.

### Streaming ecosystem alignment

Kafka, NATS JetStream, and Pulsar are append-only logs. The on-disk model
extends to distributed deployment without redesign.

## Consequences

### Positive

- Strong consistency, easy to test (same input → same output).
- Debugging is friendly; time travel is free.
- Audit, replay, and analytics fall out for free.

### Negative

- The write path is one step longer (write event, then apply) → marginal
  latency increase.
- Event schema evolution carries a cost (must remain backward compatible
  or be migrated).
- Snapshot strategy must be designed up front; otherwise startup replay
  becomes too slow.
- Querying current state is indirect (requires a projection / read model).

## Event model (implemented in phases 2–3)

```rust
pub enum DomainEvent {
    // Market data
    BookSnapshot   { symbol: Symbol, bids: Vec<Level>, asks: Vec<Level>, seq: u64 },
    BookUpdate     { symbol: Symbol, side: Side, price: Price, qty: Qty,    seq: u64 },
    Trade          { symbol: Symbol, price: Price, qty: Qty, taker_side: Side, seq: u64 },

    // Order lifecycle
    OrderAccepted  { order: Order },
    OrderRejected  { order_id: OrderId, reason: RejectReason },
    OrderCanceled  { order_id: OrderId },
    OrderReplaced  { order_id: OrderId, new: Order },
    Fill           { order_id: OrderId, fill: Fill },

    // Risk
    RiskBreach     { rule: RuleId, ctx: RiskContext },
    KillSwitchTriggered { reason: String },

    // Position
    PositionChanged { symbol: Symbol, delta: Qty, new_position: Position },
}
```

Every event carries:

- `event_id: Ulid` — globally unique, time-ordered
- `timestamp: Nanos`
- `seq: u64` — monotonic per stream
- `causation_id: Option<Ulid>` — which command produced this event

## Invariants

1. **Events are immutable.** Once written, never modified. Bugs cannot
   corrupt history.
2. **Sequence is monotonic.** Within a stream, `seq` strictly increases.
3. **Replayable.** The same event log applied to the same initial state
   produces the same final state.
4. **Idempotent apply.** `apply(snapshot, events)` is idempotent.

## Related ADRs

- [ADR-0001: Rust + Go + Python](0001-rust-hot-path-go-control-plane.md)
- [ADR-0004: Order book data structures](0004-order-book-data-structure.md)
