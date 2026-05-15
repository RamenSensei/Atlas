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

use std::collections::BinaryHeap;
use std::cmp::Reverse;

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
    Constant { nanos: u64 },
    /// Gaussian distribution (parameters in nanoseconds).
    Gaussian { mean_ns: f64, std_ns: f64 },
    /// Pareto distribution (heavy-tailed, useful for modelling spikes).
    Pareto { x_min_ns: f64, alpha: f64 },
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
        self.deliver_at_ns.cmp(&other.deliver_at_ns).then(self.seq.cmp(&other.seq))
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
