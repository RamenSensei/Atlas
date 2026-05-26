// =============================================================================
// crates/latency-model/src/lib.rs — latency distributions and deterministic injection
// -----------------------------------------------------------------------------
// Every message in a real trading system incurs latency: client to exchange
// (network), exchange-internal wire-to-matcher-to-response, and market-data
// fan-out to subscribers.
//
// Running a simulator with zero latency produces unrealistic policies (the RL
// agent learns tricks such as "cancel infinitely fast"). This crate provides
// pluggable distributions plus a `DelayedChannel` for injecting latency into
// simulated message flows.
// =============================================================================

#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::cast_precision_loss)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_possible_truncation)]

//! # `latency-model` — latency distributions and injection
//!
//! Provides:
//! - [`LatencyDistribution`] — several statistical distributions
//! - [`LatencyModel`] — deterministic latency sampler keyed by a seed
//! - [`DelayedChannel`] — delay queue for message streams

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rand::prelude::*;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

// =============================================================================
// LatencyDistribution
// =============================================================================

/// Latency distribution definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LatencyDistribution {
    /// Fixed latency.
    Constant {
        /// Constant latency in nanoseconds.
        nanos: u64,
    },
    /// Gaussian distribution (parameters in nanoseconds).
    Gaussian {
        /// Mean latency in nanoseconds.
        mean_ns: f64,
        /// Standard deviation in nanoseconds.
        std_ns: f64,
    },
    /// Pareto distribution (heavy-tailed, useful for modelling spikes).
    Pareto {
        /// Minimum latency in nanoseconds.
        x_min_ns: f64,
        /// Tail-shape parameter. Lower values produce heavier tails.
        alpha: f64,
    },
    /// Empirical CDF (sampled from a list derived from real observations).
    EmpiricalCdf {
        /// Ascending percentile values (nanoseconds).
        percentile_values: Vec<u64>,
    },
}

impl LatencyDistribution {
    /// Samples one latency value in nanoseconds.
    pub fn sample(&self, rng: &mut ChaCha8Rng) -> u64 {
        match self {
            Self::Constant { nanos } => *nanos,
            Self::Gaussian { mean_ns, std_ns } => {
                // Box-Muller transform (only one variable needed).
                let u1: f64 = rng.gen::<f64>().max(1e-12);
                let u2: f64 = rng.gen();
                let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
                ((*mean_ns + z * std_ns).max(0.0)) as u64
            }
            Self::Pareto { x_min_ns, alpha } => {
                // Inverse transform: U ~ Uniform(0,1), X = x_min / U^(1/alpha).
                let u: f64 = rng.gen::<f64>().max(1e-12);
                (x_min_ns / u.powf(1.0 / *alpha)) as u64
            }
            Self::EmpiricalCdf { percentile_values } => {
                if percentile_values.is_empty() {
                    return 0;
                }
                let idx = rng.gen_range(0..percentile_values.len());
                percentile_values[idx]
            }
        }
    }
}

// =============================================================================
// LatencyModel
// =============================================================================

/// A latency model: distribution paired with a deterministic RNG state.
pub struct LatencyModel {
    distribution: LatencyDistribution,
    rng: ChaCha8Rng,
}

impl LatencyModel {
    /// Creates a model with a deterministic seed (for reproducibility).
    pub fn new(distribution: LatencyDistribution, seed: u64) -> Self {
        Self {
            distribution,
            rng: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    /// Draws the next latency sample.
    pub fn next_delay_ns(&mut self) -> u64 {
        self.distribution.sample(&mut self.rng)
    }
}

// =============================================================================
// DelayedChannel — message queue that simulates network delay
// -----------------------------------------------------------------------------
// Usage:
//   let mut ch = DelayedChannel::new(model);
//   ch.send_at(t_now_ns, message);          // sender: enqueue with random delay
//   while let Some((t_deliver, msg)) = ch.pop_ready(current_time_ns) {
//       // receiver consumes
//   }
// =============================================================================

/// A pending delayed message.
#[derive(Debug)]
struct PendingMessage<M> {
    deliver_at_ns: u64,
    seq: u64, // stable tie-breaker so messages with equal `deliver_at` keep send order
    payload: M,
}

impl<M> PartialEq for PendingMessage<M> {
    fn eq(&self, other: &Self) -> bool {
        self.deliver_at_ns == other.deliver_at_ns && self.seq == other.seq
    }
}
impl<M> Eq for PendingMessage<M> {}
impl<M> PartialOrd for PendingMessage<M> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<M> Ord for PendingMessage<M> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Used with `BinaryHeap<Reverse<_>>` for min-heap semantics.
        self.deliver_at_ns
            .cmp(&other.deliver_at_ns)
            .then(self.seq.cmp(&other.seq))
    }
}

/// A channel that delays each message by the model's sampled latency.
pub struct DelayedChannel<M> {
    model: LatencyModel,
    heap: BinaryHeap<Reverse<PendingMessage<M>>>,
    next_seq: u64,
}

impl<M> DelayedChannel<M> {
    /// Constructs an empty channel backed by `model`.
    pub fn new(model: LatencyModel) -> Self {
        Self {
            model,
            heap: BinaryHeap::new(),
            next_seq: 0,
        }
    }

    /// Sends a message. A random delay drawn from the model is added to
    /// `send_time_ns` to compute the delivery time.
    pub fn send_at(&mut self, send_time_ns: u64, payload: M) {
        let delay = self.model.next_delay_ns();
        self.next_seq += 1;
        self.heap.push(Reverse(PendingMessage {
            deliver_at_ns: send_time_ns + delay,
            seq: self.next_seq,
            payload,
        }));
    }

    /// Drains all messages whose delivery time is `<= current_time_ns`.
    /// The result is sorted by ascending `deliver_at_ns`.
    pub fn drain_ready(&mut self, current_time_ns: u64) -> Vec<(u64, M)> {
        let mut out = Vec::new();
        while let Some(Reverse(top)) = self.heap.peek() {
            if top.deliver_at_ns > current_time_ns {
                break;
            }
            let Reverse(msg) = self.heap.pop().unwrap();
            out.push((msg.deliver_at_ns, msg.payload));
        }
        out
    }

    /// Current number of pending messages.
    pub fn pending(&self) -> usize {
        self.heap.len()
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_distribution_samples_constant() {
        let mut m = LatencyModel::new(LatencyDistribution::Constant { nanos: 100_000 }, 42);
        for _ in 0..10 {
            assert_eq!(m.next_delay_ns(), 100_000);
        }
    }

    #[test]
    fn gaussian_centered_on_mean() {
        let mut m = LatencyModel::new(
            LatencyDistribution::Gaussian {
                mean_ns: 1_000_000.0,
                std_ns: 100_000.0,
            },
            42,
        );
        let mut sum: u128 = 0;
        let n = 1000;
        for _ in 0..n {
            sum += m.next_delay_ns() as u128;
        }
        let mean = sum / n as u128;
        // Expect ~1_000_000 with 5% tolerance.
        assert!(mean > 950_000 && mean < 1_050_000, "got mean={mean}");
    }

    #[test]
    fn pareto_has_heavy_tail() {
        let mut m = LatencyModel::new(
            LatencyDistribution::Pareto {
                x_min_ns: 100_000.0,
                alpha: 1.5,
            },
            42,
        );
        let mut max_seen = 0u64;
        for _ in 0..1000 {
            max_seen = max_seen.max(m.next_delay_ns());
        }
        // Should produce outliers > 10 * x_min.
        assert!(max_seen > 1_000_000);
    }

    #[test]
    fn empirical_cdf_samples_from_list() {
        let dist = LatencyDistribution::EmpiricalCdf {
            percentile_values: vec![100, 200, 500, 1000],
        };
        let mut m = LatencyModel::new(dist, 42);
        for _ in 0..50 {
            let v = m.next_delay_ns();
            assert!([100u64, 200, 500, 1000].contains(&v));
        }
    }

    #[test]
    fn deterministic_with_same_seed() {
        let dist = LatencyDistribution::Gaussian {
            mean_ns: 1_000_000.0,
            std_ns: 100_000.0,
        };
        let mut a = LatencyModel::new(dist.clone(), 42);
        let mut b = LatencyModel::new(dist, 42);
        for _ in 0..100 {
            assert_eq!(a.next_delay_ns(), b.next_delay_ns());
        }
    }

    #[test]
    fn delayed_channel_basic_flow() {
        let model = LatencyModel::new(LatencyDistribution::Constant { nanos: 100 }, 0);
        let mut ch: DelayedChannel<&str> = DelayedChannel::new(model);
        ch.send_at(0, "msg1");
        ch.send_at(50, "msg2");
        // current=99: nothing ready (msg1 deliver_at=100, msg2 deliver_at=150)
        assert!(ch.drain_ready(99).is_empty());
        // current=100: only msg1
        let r1 = ch.drain_ready(100);
        assert_eq!(r1.len(), 1);
        assert_eq!(r1[0].1, "msg1");
        // current=200: msg2 is ready
        let r2 = ch.drain_ready(200);
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].1, "msg2");
    }

    #[test]
    fn delayed_channel_fifo_within_same_time() {
        let model = LatencyModel::new(LatencyDistribution::Constant { nanos: 10 }, 0);
        let mut ch: DelayedChannel<i32> = DelayedChannel::new(model);
        ch.send_at(0, 1);
        ch.send_at(0, 2);
        ch.send_at(0, 3);
        let r = ch.drain_ready(100);
        // Same send time -> FIFO order.
        let payloads: Vec<i32> = r.into_iter().map(|(_, p)| p).collect();
        assert_eq!(payloads, vec![1, 2, 3]);
    }
}
