// =============================================================================
// crates/persistence/src/traits.rs — abstract interfaces
// =============================================================================

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use core_types::{ClientOrderId, OrderId, Side, Symbol, Timestamp};
use matching_engine::Fill;

use crate::error::PersistenceError;

// =============================================================================
// AuditEvent — record persisted to Postgres
// -----------------------------------------------------------------------------
// A unified "event envelope" whose fields map onto the `atlas_order_events`
// table. Callers construct the value; stores persist it.
// =============================================================================

/// Audit event type (matches the SQL `event_type` column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditEventType {
    /// Order accepted by risk and submitted to the engine.
    OrderPlaced,
    /// Order rejected by risk.
    OrderRejected,
    /// Order partially or fully filled.
    OrderFilled,
    /// Cancel succeeded.
    OrderCanceled,
    /// Replace succeeded.
    OrderReplaced,
    /// A trade event from the maker side.
    Trade,
}

impl AuditEventType {
    /// Returns the column value written for this variant.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OrderPlaced => "place",
            Self::OrderRejected => "reject",
            Self::OrderFilled => "fill",
            Self::OrderCanceled => "cancel",
            Self::OrderReplaced => "replace",
            Self::Trade => "trade",
        }
    }
}

/// Audit event awaiting persistence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    /// Business-layer sequence number (`EventEnvelope.seq`).
    pub event_seq: u64,
    /// Event type.
    pub event_type: AuditEventType,
    /// Wall-clock time the event occurred.
    pub occurred_at: Timestamp,
    /// Order id this event relates to.
    pub order_id: OrderId,
    /// Optional client-provided id.
    pub client_id: Option<ClientOrderId>,
    /// Trading symbol.
    pub symbol: Option<Symbol>,
    /// Order side.
    pub side: Option<Side>,
    /// Free-form JSON payload (business-defined).
    pub payload: serde_json::Value,
}

// =============================================================================
// FillRecord — record persisted to ClickHouse
// =============================================================================

/// Fill record awaiting persistence in ClickHouse.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillRecord {
    /// Global trade id.
    pub trade_id: u64,
    /// Trading symbol.
    pub symbol: String,
    /// Maker order id.
    pub maker_order_id: u64,
    /// Taker order id.
    pub taker_order_id: u64,
    /// Taker side, encoded as `"buy"` or `"sell"`.
    pub taker_side: String,
    /// Trade price as raw `i64` (`scale=8`).
    pub price_raw: i64,
    /// Trade quantity as raw `i64`.
    pub qty_raw: i64,
    /// Nanosecond timestamp (stored as `DateTime64(9)`).
    pub ts_nanos: i64,
}

impl From<Fill> for FillRecord {
    fn from(f: Fill) -> Self {
        Self {
            trade_id: f.trade_id,
            symbol: f.symbol.to_string(),
            maker_order_id: f.maker_order_id.raw(),
            taker_order_id: f.taker_order_id.raw(),
            taker_side: match f.taker_side {
                Side::Buy => "buy".to_string(),
                Side::Sell => "sell".to_string(),
            },
            price_raw: f.price.raw(),
            qty_raw: f.qty.raw(),
            ts_nanos: f.ts.nanos(),
        }
    }
}

// =============================================================================
// Storage traits
// =============================================================================

/// Audit-log writer.
#[async_trait]
pub trait AuditStore: Send + Sync {
    /// Writes a single event.
    async fn write_event(&self, event: AuditEvent) -> Result<(), PersistenceError>;

    /// Records a kill-switch transition.
    async fn write_kill_switch(
        &self,
        on: bool,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<(), PersistenceError>;

    /// Returns every event for `order_id` (used by audit / debug tools).
    async fn fetch_order_history(
        &self,
        order_id: OrderId,
    ) -> Result<Vec<AuditEvent>, PersistenceError>;
}

/// Fill time-series writer.
#[async_trait]
pub trait FillTimeSeriesStore: Send + Sync {
    /// Writes a batch of fills (batched inserts are far cheaper).
    async fn write_batch(&self, fills: &[FillRecord]) -> Result<(), PersistenceError>;

    /// Convenience for single-record callers (delegates to `write_batch`).
    async fn write_one(&self, fill: FillRecord) -> Result<(), PersistenceError> {
        self.write_batch(std::slice::from_ref(&fill)).await
    }
}
