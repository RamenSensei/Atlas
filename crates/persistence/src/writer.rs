// =============================================================================
// crates/persistence/src/writer.rs — background writers
// -----------------------------------------------------------------------------
// The hot path (the `PlaceOrder` gRPC handler) must not wait for disk I/O.
// The standard pattern is to push outstanding writes onto a channel and let a
// background task batch and flush them.
//
// Two `spawn_*` functions are provided:
//   spawn_audit_writer  — receives `AuditEvent`, batches into Postgres
//   spawn_fill_writer   — receives `FillRecord`, batches into ClickHouse
//
// Each writer returns a handle:
//   - `Handle::send(item)`            non-blocking enqueue
//   - `Handle::send_kill_switch(...)` priority event
//
// Background strategy: accumulate up to `MAX_BATCH` items or wait at most
// `MAX_LINGER`, whichever comes first. On channel close the residual batch is
// flushed before the task exits.
// =============================================================================

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;
use tracing::{error, info, warn};

use crate::error::PersistenceError;
use crate::traits::{AuditEvent, AuditStore, FillRecord, FillTimeSeriesStore};

// =============================================================================
// Batch parameters
// =============================================================================

/// Maximum items per batch.
const MAX_BATCH: usize = 256;
/// Maximum time to wait while accumulating.
const MAX_LINGER: Duration = Duration::from_millis(50);
/// Channel buffer depth.
const CHANNEL_BUF: usize = 4096;

// =============================================================================
// AuditWriterHandle
// =============================================================================

/// Handle for sending audit events to the background writer.
#[derive(Clone)]
pub struct AuditWriterHandle {
    tx: mpsc::Sender<AuditCmd>,
}

enum AuditCmd {
    Event(Box<AuditEvent>),
    KillSwitch {
        on: bool,
        actor: String,
        reason: Option<String>,
    },
}

impl AuditWriterHandle {
    /// Non-blocking enqueue. Returns `ChannelClosed` if the writer is gone or
    /// the channel is full.
    pub fn send_event(&self, event: AuditEvent) -> Result<(), PersistenceError> {
        self.tx
            .try_send(AuditCmd::Event(Box::new(event)))
            .map_err(|_| PersistenceError::ChannelClosed)
    }

    /// Enqueues a kill-switch transition.
    pub fn send_kill_switch(
        &self,
        on: bool,
        actor: String,
        reason: Option<String>,
    ) -> Result<(), PersistenceError> {
        self.tx
            .try_send(AuditCmd::KillSwitch { on, actor, reason })
            .map_err(|_| PersistenceError::ChannelClosed)
    }
}

/// Spawns the background audit writer.
pub fn spawn_audit_writer(store: Arc<dyn AuditStore>) -> AuditWriterHandle {
    let (tx, mut rx) = mpsc::channel::<AuditCmd>(CHANNEL_BUF);
    tokio::spawn(async move {
        let mut batch: Vec<AuditEvent> = Vec::with_capacity(MAX_BATCH);
        let mut deadline = Instant::now() + MAX_LINGER;

        loop {
            tokio::select! {
                cmd = rx.recv() => {
                    match cmd {
                        Some(AuditCmd::Event(e)) => {
                            batch.push(*e);
                            if batch.len() >= MAX_BATCH {
                                flush_audit(&store, &mut batch).await;
                                deadline = Instant::now() + MAX_LINGER;
                            }
                        }
                        Some(AuditCmd::KillSwitch { on, actor, reason }) => {
                            // Kill-switch writes go through immediately; flush
                            // the current batch first to preserve ordering.
                            if !batch.is_empty() {
                                flush_audit(&store, &mut batch).await;
                            }
                            if let Err(e) = store
                                .write_kill_switch(on, &actor, reason.as_deref())
                                .await
                            {
                                error!(error = %e, "kill_switch write failed");
                            }
                        }
                        None => {
                            // Channel closed: drain the residual batch, then exit.
                            flush_audit(&store, &mut batch).await;
                            info!("audit writer exiting");
                            return;
                        }
                    }
                }
                _ = tokio::time::sleep_until(deadline) => {
                    if !batch.is_empty() {
                        flush_audit(&store, &mut batch).await;
                    }
                    deadline = Instant::now() + MAX_LINGER;
                }
            }
        }
    });

    AuditWriterHandle { tx }
}

async fn flush_audit(store: &Arc<dyn AuditStore>, batch: &mut Vec<AuditEvent>) {
    if batch.is_empty() {
        return;
    }
    // Sequential writes are sufficient here; a future iteration could use a
    // multi-row INSERT.
    for ev in batch.drain(..) {
        if let Err(e) = store.write_event(ev).await {
            warn!(error = %e, "audit write failed");
        }
    }
}

// =============================================================================
// FillWriterHandle
// =============================================================================

/// Handle for sending fills to the background writer.
#[derive(Clone)]
pub struct FillWriterHandle {
    tx: mpsc::Sender<FillRecord>,
}

impl FillWriterHandle {
    /// Enqueues a fill.
    pub fn send(&self, f: FillRecord) -> Result<(), PersistenceError> {
        self.tx
            .try_send(f)
            .map_err(|_| PersistenceError::ChannelClosed)
    }
}

/// Spawns the background fill writer.
pub fn spawn_fill_writer(store: Arc<dyn FillTimeSeriesStore>) -> FillWriterHandle {
    let (tx, mut rx) = mpsc::channel::<FillRecord>(CHANNEL_BUF);
    tokio::spawn(async move {
        let mut batch: Vec<FillRecord> = Vec::with_capacity(MAX_BATCH);
        let mut deadline = Instant::now() + MAX_LINGER;

        loop {
            tokio::select! {
                f = rx.recv() => {
                    match f {
                        Some(f) => {
                            batch.push(f);
                            if batch.len() >= MAX_BATCH {
                                flush_fills(&store, &mut batch).await;
                                deadline = Instant::now() + MAX_LINGER;
                            }
                        }
                        None => {
                            flush_fills(&store, &mut batch).await;
                            info!("fill writer exiting");
                            return;
                        }
                    }
                }
                _ = tokio::time::sleep_until(deadline) => {
                    if !batch.is_empty() {
                        flush_fills(&store, &mut batch).await;
                    }
                    deadline = Instant::now() + MAX_LINGER;
                }
            }
        }
    });

    FillWriterHandle { tx }
}

async fn flush_fills(store: &Arc<dyn FillTimeSeriesStore>, batch: &mut Vec<FillRecord>) {
    if batch.is_empty() {
        return;
    }
    if let Err(e) = store.write_batch(batch).await {
        warn!(error = %e, count = batch.len(), "fill batch write failed");
    }
    batch.clear();
}

// =============================================================================
// Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{InMemoryAudit, InMemoryFillTs};
    use crate::traits::AuditEventType;
    use core_types::{OrderId, Timestamp};

    #[tokio::test]
    async fn audit_writer_flushes_on_close() {
        // Keep two `Arc`s: one as the trait object handed to the writer, one
        // retained by the test to inspect via `snapshot()`.
        let mem = Arc::new(InMemoryAudit::new());
        let store: Arc<dyn AuditStore> = mem.clone();
        let handle = spawn_audit_writer(store);

        for seq in 1..=5_u64 {
            handle
                .send_event(AuditEvent {
                    event_seq: seq,
                    event_type: AuditEventType::OrderPlaced,
                    occurred_at: Timestamp::from_nanos(seq as i64),
                    order_id: OrderId::from_raw(seq),
                    client_id: None,
                    symbol: None,
                    side: None,
                    payload: serde_json::json!({"seq": seq}),
                })
                .unwrap();
        }
        drop(handle);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(mem.snapshot().len(), 5);
    }

    #[tokio::test]
    async fn fill_writer_batches() {
        let mem = Arc::new(InMemoryFillTs::new());
        let store: Arc<dyn FillTimeSeriesStore> = mem.clone();
        let handle = spawn_fill_writer(store);
        for i in 0..10_u64 {
            handle
                .send(FillRecord {
                    trade_id: i,
                    symbol: "BTC-USD".into(),
                    maker_order_id: i + 100,
                    taker_order_id: i + 200,
                    taker_side: "buy".into(),
                    price_raw: 100,
                    qty_raw: 1,
                    ts_nanos: 0,
                })
                .unwrap();
        }
        drop(handle);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(mem.snapshot().len(), 10);
    }

    #[tokio::test]
    async fn audit_writer_kill_switch_recorded() {
        let mem = Arc::new(InMemoryAudit::new());
        let store: Arc<dyn AuditStore> = mem.clone();
        let handle = spawn_audit_writer(store);
        handle
            .send_kill_switch(true, "admin".into(), Some("test".into()))
            .unwrap();
        drop(handle);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(mem.kill_history().len(), 1);
    }
}
