// =============================================================================
// services/order-gateway/src/state.rs — shared engine state
// -----------------------------------------------------------------------------
// Bundles the matching engine, risk engine, and order book into a single
// domain-state instance. Every gRPC handler operates on an
// `Arc<EngineState>`.
//
// Notes:
//   - Single-symbol instance for now; multi-symbol support is a later phase.
//   - `Mutex` is sufficient given current throughput; lock-free / actor
//     redesign will follow.
//   - Holds `tokio::sync::broadcast` channels for fan-out streaming of fills
//     and book snapshots.
// =============================================================================

use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::broadcast;

use book_core::{BTreeBook, BookUpdate, OrderBook};
use core_types::{OrderId, OrderIdGenerator, Symbol};
use matching_engine::{ExecutionReport, Fill, MatchingEngine};
use persistence::{AuditWriterHandle, FillWriterHandle};
use risk_engine::{rules, RiskContext, RiskEngine};

// =============================================================================
// EngineState
// =============================================================================

/// State shared between gRPC handlers and the matching domain.
pub struct EngineState {
    /// Active symbol (single-symbol mode).
    pub symbol: Symbol,
    /// Matching engine.
    pub engine: Mutex<MatchingEngine>,
    /// Order book (used for snapshot queries and broadcast).
    pub book: Mutex<BTreeBook>,
    /// Risk engine.
    pub risk: Mutex<RiskEngine>,
    /// Risk context (positions, kill switch).
    pub ctx: Mutex<RiskContext>,
    /// Global lock-free `OrderId` generator.
    pub id_gen: OrderIdGenerator,

    /// Broadcast channel for fills.
    pub fill_tx: broadcast::Sender<Fill>,
    /// Broadcast channel for order-book updates.
    pub book_tx: broadcast::Sender<book_core::BookSnapshot>,
    /// Broadcast channel for execution reports.
    pub exec_tx: broadcast::Sender<ExecutionReport>,

    /// Optional audit writer (`None` when Postgres is unavailable).
    pub audit_writer: Option<AuditWriterHandle>,
    /// Optional fill time-series writer (`None` when ClickHouse is unavailable).
    pub fill_writer: Option<FillWriterHandle>,
}

impl EngineState {
    /// Creates a new instance with optional persistence writers.
    pub fn with_persistence(
        symbol: Symbol,
        audit_writer: Option<AuditWriterHandle>,
        fill_writer: Option<FillWriterHandle>,
    ) -> Arc<Self> {
        let mut risk = RiskEngine::new();
        // Default rule set.
        risk.register(Box::new(rules::MaxOrderQty {
            max_qty: core_types::Qty::new(10_000_000_000),
        }))
        .ok();
        risk.register(Box::new(rules::MaxOpenOrders { max: 10_000 }))
            .ok();
        risk.register(Box::new(rules::KillSwitch)).ok();
        risk.register(Box::new(rules::DailyLossLimit {
            max_loss_raw: i128::MAX,
        }))
        .ok();

        let (fill_tx, _) = broadcast::channel(1024);
        let (book_tx, _) = broadcast::channel(64);
        let (exec_tx, _) = broadcast::channel(1024);

        Arc::new(Self {
            symbol,
            engine: Mutex::new(MatchingEngine::new(symbol)),
            book: Mutex::new(BTreeBook::new()),
            risk: Mutex::new(risk),
            ctx: Mutex::new(RiskContext::new()),
            id_gen: OrderIdGenerator::new(1),
            fill_tx,
            book_tx,
            exec_tx,
            audit_writer,
            fill_writer,
        })
    }

    /// Returns the latest order-book snapshot (top 50 levels).
    pub fn book_snapshot(&self) -> book_core::BookSnapshot {
        self.book.lock().snapshot(50)
    }

    /// Applies a batch of book updates to the shared snapshot book.
    pub fn apply_book_updates<I>(&self, updates: I)
    where
        I: IntoIterator<Item = BookUpdate>,
    {
        let mut book = self.book.lock();
        for update in updates {
            let _ = book.apply_update(update);
        }
    }

    /// Applies one book update to the shared snapshot book.
    pub fn apply_book_update(&self, update: BookUpdate) {
        self.apply_book_updates(std::iter::once(update));
    }

    /// Publishes the current book snapshot and refreshes book gauges.
    pub fn publish_book_snapshot(&self) -> book_core::BookSnapshot {
        let snap = self.book_snapshot();
        self.record_book_metrics(&snap);
        let _ = self.book_tx.send(snap.clone());
        snap
    }

    /// Refreshes best-price and level-count metrics from a snapshot.
    pub fn record_book_metrics(&self, snap: &book_core::BookSnapshot) {
        let sym_label = self.symbol.as_str().to_string();
        if let Some(b) = snap.bids.first() {
            observability::metrics::BOOK_BEST_BID
                .with_label_values(&[&sym_label])
                .set(b.price.raw());
        }
        if let Some(a) = snap.asks.first() {
            observability::metrics::BOOK_BEST_ASK
                .with_label_values(&[&sym_label])
                .set(a.price.raw());
        }
        observability::metrics::BOOK_LEVEL_COUNT
            .with_label_values(&[&sym_label, "bid"])
            .set(snap.bids.len() as i64);
        observability::metrics::BOOK_LEVEL_COUNT
            .with_label_values(&[&sym_label, "ask"])
            .set(snap.asks.len() as i64);
    }

    /// Returns a fresh `OrderId`.
    pub fn next_order_id(&self) -> OrderId {
        self.id_gen.next()
    }
}
