//! Replay driver: steps an `EventLog` through the risk/matching/book
//! subsystems and rebuilds state.
//!
//! The pacing policy is selected via [`ReplayMode`]:
//! - `Deterministic` — no sleep, used for backtests and CI
//! - `Accelerated { speed }` — paced by event timestamps, scaled by `speed`
//! - `RealTime` — paced strictly by wall-clock deltas
//! - `StepByStep` — manual single-step (interactive debugging)

use std::time::{Duration, Instant};

use tracing::info;

use book_core::{BTreeBook, OrderBook};
use core_types::Symbol;
use matching_engine::MatchingEngine;
use risk_engine::{Decision, RiskContext, RiskEngine};

use crate::error::ReplayError;
use crate::event::{DomainEvent, EventEnvelope};

/// Pacing policy for replay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReplayMode {
    /// No delay; advance as fast as possible (backtest, CI).
    Deterministic,
    /// Pace by event-timestamp deltas, scaled by `speed`.
    Accelerated {
        /// 1.0 = real-time, 10.0 = 10x.
        speed: f64,
    },
    /// Strict real-time pacing (demos, incident replay).
    RealTime,
    /// Manual single-step (interactive debugging).
    StepByStep,
}

impl Default for ReplayMode {
    fn default() -> Self {
        Self::Deterministic
    }
}

/// Replays events into the (risk + match + book) subsystems to rebuild state.
///
/// # Invariants
///
/// 1. Same `events` + same initial state + `ReplayMode::Deterministic`
///    yield the same final state.
/// 2. `final_state.checksum` is platform-independent (i64 arithmetic,
///    BTreeMap ordering).
pub struct ReplayDriver {
    /// Matching engine (single symbol in this phase).
    pub engine: MatchingEngine,
    /// Order book (maintained from matching + book updates).
    pub book: BTreeBook,
    /// Risk engine.
    pub risk: RiskEngine,
    /// Risk context (positions, kill switch, market snapshots).
    pub ctx: RiskContext,

    mode: ReplayMode,
    processed: usize,
    rejected: usize,
    fills: usize,
}

impl ReplayDriver {
    /// Build a single-symbol driver.
    #[must_use]
    pub fn new(symbol: Symbol, risk: RiskEngine, mode: ReplayMode) -> Self {
        Self {
            engine: MatchingEngine::new(symbol),
            book: BTreeBook::new(),
            risk,
            ctx: RiskContext::new(),
            mode,
            processed: 0,
            rejected: 0,
            fills: 0,
        }
    }

    /// Replay a batch of events end to end.
    pub fn run(&mut self, events: &[EventEnvelope]) -> Result<(), ReplayError> {
        if events.is_empty() {
            return Ok(());
        }

        // First event's ts is the anchor for RealTime / Accelerated pacing.
        let start_ts = events[0].ts.nanos();
        let wall_start = Instant::now();

        for env in events {
            self.maybe_sleep(env, start_ts, wall_start);
            self.process_one(env)?;
        }
        info!(
            processed = self.processed,
            rejected = self.rejected,
            fills = self.fills,
            "replay finished"
        );
        Ok(())
    }

    /// Process a single event.
    pub fn process_one(&mut self, env: &EventEnvelope) -> Result<(), ReplayError> {
        self.processed += 1;
        match &env.event {
            DomainEvent::MarketTick(me) => {
                if let market_data::MarketEventKind::Book(bu) = &me.kind {
                    self.book.apply_update(bu.clone()).map_err(|e| {
                        ReplayError::Corrupted(format!("book apply: {e}"))
                    })?;
                    // Refresh the market snapshot in the risk context.
                    let snap = risk_engine::context::MarketSnapshot {
                        best_bid: self.book.best_bid().map(|(p, _)| p),
                        best_ask: self.book.best_ask().map(|(p, _)| p),
                        mark_price: self.book.mid_price(),
                    };
                    self.ctx.markets.insert(me.symbol, snap);
                }
                // Trade / Heartbeat: not handled here.
            }
            DomainEvent::OrderPlaced(order) => {
                let order = (**order).clone();
                let decision = self.risk.evaluate(&self.ctx, &order);
                if let Decision::Rejected(_) = decision {
                    self.rejected += 1;
                    return Ok(());
                }
                let fx = self.engine.place_order(order).map_err(|e| {
                    ReplayError::Corrupted(format!("match: {e}"))
                })?;
                for f in &fx.fills {
                    self.fills += 1;
                    self.ctx
                        .apply_fill(f.symbol, f.taker_side, f.price, f.qty);
                }
                for u in fx.book_updates {
                    self.book.apply_update(u).map_err(|e| {
                        ReplayError::Corrupted(format!("book apply: {e}"))
                    })?;
                }
            }
            DomainEvent::OrderCancelRequested { order_id, .. } => {
                let _ = self.engine.cancel(*order_id, env.ts);
            }
            DomainEvent::KillSwitchToggled { on, .. } => {
                self.ctx.kill_switch_on = *on;
            }
            DomainEvent::ConfigChanged { .. }
            | DomainEvent::SystemStarted { .. }
            | DomainEvent::SystemStopped
            | DomainEvent::ExecReport(_)
            | DomainEvent::Filled(_)
            | DomainEvent::OrderRejected { .. }
            | DomainEvent::PositionChanged { .. }
            | DomainEvent::OrderReplaceRequested { .. }
            | DomainEvent::BookUpdated { .. } => {
                // Derived events; regenerated by the driver during replay.
            }
        }
        Ok(())
    }

    fn maybe_sleep(&self, env: &EventEnvelope, start_ts: i64, wall_start: Instant) {
        match self.mode {
            ReplayMode::Deterministic | ReplayMode::StepByStep => {}
            ReplayMode::RealTime => {
                let target = Duration::from_nanos(
                    (env.ts.nanos() - start_ts).max(0) as u64,
                );
                let elapsed = wall_start.elapsed();
                if target > elapsed {
                    std::thread::sleep(target - elapsed);
                }
            }
            ReplayMode::Accelerated { speed } if speed > 0.0 => {
                let target_ns = ((env.ts.nanos() - start_ts).max(0) as f64) / speed;
                let target = Duration::from_nanos(target_ns as u64);
                let elapsed = wall_start.elapsed();
                if target > elapsed {
                    std::thread::sleep(target - elapsed);
                }
            }
            ReplayMode::Accelerated { .. } => {
                // speed <= 0 falls back to Deterministic.
            }
        }
    }

    /// Summary statistics for the run.
    #[must_use]
    pub fn stats(&self) -> ReplayStats {
        ReplayStats {
            processed: self.processed,
            rejected: self.rejected,
            fills: self.fills,
            final_book_checksum: self.book.checksum(),
        }
    }
}

/// Aggregate statistics from a replay run (consumed by `BacktestReport` and
/// test assertions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayStats {
    /// Events processed.
    pub processed: usize,
    /// Risk rejections.
    pub rejected: usize,
    /// Fills.
    pub fills: usize,
    /// Final book checksum (must match across identical inputs).
    pub final_book_checksum: u64,
}
