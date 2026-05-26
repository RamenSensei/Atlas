// =============================================================================
// crates/persistence/src/memory.rs — in-memory mock implementations
// -----------------------------------------------------------------------------
// Used in unit tests and when persistence is disabled at runtime.
// Backed by `Mutex<Vec<...>>`.
// =============================================================================

use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;

use core_types::OrderId;

use crate::error::PersistenceError;
use crate::traits::{AuditEvent, AuditStore, FillRecord, FillTimeSeriesStore};

// =============================================================================
// InMemoryAudit
// =============================================================================

type Shared<T> = Arc<Mutex<T>>;
type KillSwitchHistory = Vec<(bool, String, Option<String>)>;

/// In-memory audit store, intended for tests.
#[derive(Debug, Clone, Default)]
pub struct InMemoryAudit {
    events: Shared<Vec<AuditEvent>>,
    kill_history: Shared<KillSwitchHistory>,
}

impl InMemoryAudit {
    /// Creates an empty instance.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a clone of every recorded event (test helper).
    #[must_use]
    pub fn snapshot(&self) -> Vec<AuditEvent> {
        self.events.lock().clone()
    }

    /// Returns the kill-switch transition history.
    #[must_use]
    pub fn kill_history(&self) -> Vec<(bool, String, Option<String>)> {
        self.kill_history.lock().clone()
    }
}

#[async_trait]
impl AuditStore for InMemoryAudit {
    async fn write_event(&self, event: AuditEvent) -> Result<(), PersistenceError> {
        self.events.lock().push(event);
        Ok(())
    }

    async fn write_kill_switch(
        &self,
        on: bool,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<(), PersistenceError> {
        self.kill_history
            .lock()
            .push((on, actor.to_string(), reason.map(String::from)));
        Ok(())
    }

    async fn fetch_order_history(
        &self,
        order_id: OrderId,
    ) -> Result<Vec<AuditEvent>, PersistenceError> {
        Ok(self
            .events
            .lock()
            .iter()
            .filter(|e| e.order_id == order_id)
            .cloned()
            .collect())
    }
}

// =============================================================================
// InMemoryFillTs
// =============================================================================

/// In-memory fill time-series store, intended for tests.
#[derive(Debug, Clone, Default)]
pub struct InMemoryFillTs {
    fills: Arc<Mutex<Vec<FillRecord>>>,
}

impl InMemoryFillTs {
    /// Creates an empty instance.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a clone of every recorded fill.
    #[must_use]
    pub fn snapshot(&self) -> Vec<FillRecord> {
        self.fills.lock().clone()
    }
}

#[async_trait]
impl FillTimeSeriesStore for InMemoryFillTs {
    async fn write_batch(&self, fills: &[FillRecord]) -> Result<(), PersistenceError> {
        let mut g = self.fills.lock();
        g.extend_from_slice(fills);
        Ok(())
    }
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::{AuditEvent, AuditEventType};
    use core_types::Timestamp;

    fn ev(seq: u64) -> AuditEvent {
        AuditEvent {
            event_seq: seq,
            event_type: AuditEventType::OrderPlaced,
            occurred_at: Timestamp::from_nanos(seq as i64 * 1_000),
            order_id: OrderId::from_raw(seq),
            client_id: None,
            symbol: None,
            side: None,
            payload: serde_json::json!({"seq": seq}),
        }
    }

    #[tokio::test]
    async fn in_memory_write_and_query() {
        let store = InMemoryAudit::new();
        store.write_event(ev(1)).await.unwrap();
        store.write_event(ev(2)).await.unwrap();
        let hist = store
            .fetch_order_history(OrderId::from_raw(1))
            .await
            .unwrap();
        assert_eq!(hist.len(), 1);
    }

    #[tokio::test]
    async fn in_memory_kill_switch_history() {
        let store = InMemoryAudit::new();
        store
            .write_kill_switch(true, "admin", Some("test"))
            .await
            .unwrap();
        store.write_kill_switch(false, "admin", None).await.unwrap();
        let h = store.kill_history();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0], (true, "admin".to_string(), Some("test".to_string())));
        assert_eq!(h[1], (false, "admin".to_string(), None));
    }

    #[tokio::test]
    async fn in_memory_fill_batch() {
        let store = InMemoryFillTs::new();
        let fr = FillRecord {
            trade_id: 1,
            symbol: "BTC-USD".into(),
            maker_order_id: 100,
            taker_order_id: 200,
            taker_side: "buy".into(),
            price_raw: 100_000,
            qty_raw: 50,
            ts_nanos: 123,
        };
        store.write_batch(&[fr.clone(), fr]).await.unwrap();
        assert_eq!(store.snapshot().len(), 2);
    }
}
