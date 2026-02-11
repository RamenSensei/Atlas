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

/// In-memory audit store, intended for tests.
#[derive(Debug, Clone, Default)]
pub struct InMemoryAudit {
    events: Arc<Mutex<Vec<AuditEvent>>>,
    kill_history: Arc<Mutex<Vec<(bool, String, Option<String>)>>>,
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
