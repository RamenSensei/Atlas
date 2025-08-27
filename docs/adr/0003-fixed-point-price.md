# ADR-0003: Represent price as i64 fixed-point, not f64

- **Status:** Accepted
- **Date:** 2025-11-01

## Context

Price and quantity need exact representation. Candidates:

1. `f64` floating point
2. `i64` fixed-point (scale = 10^N)
3. `rust_decimal::Decimal` (arbitrary-precision decimal)
4. `bigdecimal::BigDecimal`

## Decision

On the hot path, use **`i64` fixed-point**. At boundaries (JSON, SQL),
convert through `rust_decimal::Decimal`.

Concretely:

- `Price(i64)`, with scale determined by `Symbol`. For example, BTC-USD has
  scale = 8, so 1 unit = 0.00000001 USD.
- `Qty(i64)`, with its own scale.
- A symbol metadata table declares `price_scale` and `qty_scale` per symbol.

## Rationale

### Floating point cannot exactly represent decimal fractions

```
0.1 + 0.2 = 0.30000000000000004   // the classic f64 trap
```

The IEEE 754 binary representation of 0.1 is non-terminating; truncation
introduces error.

In a financial setting, a $50,000.10 limit price that drifts to
$50,000.0999999... after a few arithmetic operations no longer matches
itself in the order book. This is real "missing money."

### f64 results vary by CPU

- x87 80-bit extended precision vs SSE2 64-bit differ.
- Fused multiply-add (FMA) on or off changes results.
- `-ffast-math` compiler flags introduce non-deterministic behavior.

That breaks **deterministic replay** — the core invariant from ADR-0002.

### Comparison and ordering hazards

- `NaN != NaN` by IEEE 754 design.
- `+0.0 == -0.0` but with different bit patterns.
- `f64` implements `PartialOrd`, not `Ord`.

An order book keyed on `BTreeMap<Price, Level>` requires `Ord` on the key.
Wrapping `f64` in `NotNan` works but adds cognitive overhead.

### i64 arithmetic is fast

- On modern CPUs, integer add/sub/mul takes 1–3 cycles; f64 is the same or
  slower, especially for division.
- No NaN / Inf checks, friendly to branch prediction.
- SIMD integer instructions are rich (AVX2 / AVX-512).

### `rust_decimal` is too slow on the hot path

- A 12–16 byte struct with branchy arithmetic.
- 10–50× slower than `i64` in microbenchmarks.
- Appropriate at the boundary (JSON "50000.12" → internal `Price`), not
  inside inner loops.

## Design details

### Scale selection

| Asset class | `price_scale` | `qty_scale` | Unit |
| --- | --- | --- | --- |
| Crypto (BTC-USD) | 8 | 8 | 1e-8 = 1-satoshi precision |
| Equities (USD) | 4 | 0 | 1e-4 = $0.0001; shares integer |
| Options | 4 | 0 | as above |
| FX (USD/JPY) | 5 | 2 | 1e-5 price; JPY to the sen |

Atlas-MARS phase 1 defaults to scale = 8 (crypto-friendly).

### `i64` range

- `i64::MAX ≈ 9.2 × 10^18`
- Scale = 8 → max representable price ≈ 9.2 × 10^10 = ~$92 billion (more
  than sufficient).
- Scale = 18 (wei-level precision) → max ≈ $9,200; insufficient, would
  require `i128`.

For crypto with 8-digit precision, `Price` / `Qty` are safe. Wei-level
precision would require switching to `i128` (or `u128` for non-negative
amounts).

### Overflow handling

We enable `overflow-checks = true` in `Cargo.toml`'s release profile, so
release builds panic on overflow rather than silently wrapping. On hot-path
critical sections we use `checked_add` / `checked_mul` explicitly.

### Display and JSON serialization

- `Debug` / `Display`: `Price(50000_12345678)` prints as `"50000.12345678"`.
- JSON: two options — string (avoids JS big-integer overflow) or i64.
- Atlas-MARS uses **string** (consistent with the Coinbase API).

```rust
// Sketch:
impl Display for Price {
    fn fmt(...) {
        let (int_part, frac_part) = (self.0 / SCALE, self.0 % SCALE);
        write!(f, "{}.{:0width$}", int_part, frac_part.abs(), width = DIGITS)
    }
}
```

## Consequences

### Positive

- Fully deterministic (same input → same output).
- Fast (native integer arithmetic).
- `Ord` / `Eq` / `Hash` directly available.
- Easy to test (no NaN, no `-0.0`).

### Negative

- Scales must be decided up front; runtime changes are difficult.
- Cross-venue normalization required when scales differ per exchange.
- Display and parsing must be hand-implemented (`crates/core-types`
  provides this).

## Implementation locations

- `crates/core-types/src/price.rs` — `Price` type and arithmetic.
- `crates/core-types/src/qty.rs` — `Qty` type.
- `crates/core-types/src/scale.rs` — scale table and conversions.

## References

- [What Every Computer Scientist Should Know About Floating-Point Arithmetic](https://docs.oracle.com/cd/E19957-01/806-3568/ncg_goldberg.html)
- Coinbase Exchange API (prices transmitted as strings to avoid JS
  big-integer issues).
- LMAX Disruptor — also uses integer fixed-point for price.
