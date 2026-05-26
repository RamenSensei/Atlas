// =============================================================================
// crates/persistence/src/postgres.rs — Postgres-backed AuditStore
// -----------------------------------------------------------------------------
// Built on the `sqlx` async Postgres client.
//   1. Uses a connection pool (`PgPool`) for tokio multi-task fan-out.
//   2. Statements are hand-rolled strings (not `query!`) so we do not need a
//      live `DATABASE_URL` at build time.
//   3. JSONB payloads are wrapped in `sqlx::types::Json`.
//   4. Migrations (`0001_initial_audit.sql`) are applied on connect.
// =============================================================================

use async_trait::async_trait;
use sqlx::postgres::{PgPool, PgPoolOptions};
use tracing::{debug, info};

use core_types::OrderId;

use crate::error::PersistenceError;
use crate::traits::{AuditEvent, AuditStore};

// =============================================================================
// PostgresConfig
// =============================================================================

/// Connection settings for Postgres.
#[derive(Debug, Clone)]
pub struct PostgresConfig {
    /// `postgres://user:pass@host:port/db`
    pub url: String,
    /// Maximum number of pooled connections.
    pub max_connections: u32,
}

impl Default for PostgresConfig {
    fn default() -> Self {
        Self {
            url: "postgres://atlas:atlas_dev_password@localhost:5432/atlas".into(),
            max_connections: 8,
        }
    }
}

// =============================================================================
// PostgresAuditStore
// =============================================================================

/// Postgres-backed [`AuditStore`].
pub struct PostgresAuditStore {
    pool: PgPool,
}

impl PostgresAuditStore {
    /// Opens the pool and applies migrations.
    pub async fn connect(cfg: PostgresConfig) -> Result<Self, PersistenceError> {
        let pool = PgPoolOptions::new()
            .max_connections(cfg.max_connections)
            .acquire_timeout(std::time::Duration::from_secs(5))
            .connect(&cfg.url)
            .await?;
        info!(url = %cfg.url, "PostgresAuditStore connected");

        let store = Self { pool };
        store.apply_migrations().await?;
        Ok(store)
    }

    /// Runs every `migrations/*.sql` file (no version table; statements are
    /// idempotent via `IF NOT EXISTS`).
    ///
    /// Production setups should switch to `sqlx::migrate!()`, which expects
    /// `<version>_<name>.sql` files and maintains the `_sqlx_migrations`
    /// table. This phase keeps things simple.
    async fn apply_migrations(&self) -> Result<(), PersistenceError> {
        // Inlined SQL avoids the build-time file dependency.
        let sql = include_str!("../migrations/0001_initial_audit.sql");
        sqlx::raw_sql(sql).execute(&self.pool).await?;
        debug!("postgres migrations applied");
        Ok(())
    }

    /// Returns the underlying pool for ad-hoc queries.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

// =============================================================================
// AuditStore impl
// =============================================================================

#[async_trait]
impl AuditStore for PostgresAuditStore {
    async fn write_event(&self, event: AuditEvent) -> Result<(), PersistenceError> {
        let side_str = event.side.map(|s| match s {
            core_types::Side::Buy => "buy",
            core_types::Side::Sell => "sell",
        });

        let order_id_hex = format!("{:016x}", event.order_id.raw());
        let client_id_str = event.client_id.as_ref().map(|c| c.as_str().to_string());
        let symbol_str = event.symbol.as_ref().map(|s| s.as_str().to_string());

        sqlx::query(
            r#"
            INSERT INTO atlas_order_events
              (event_seq, event_type, occurred_at, order_id_hex, client_id, symbol, side, payload)
            VALUES
              ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(event.event_seq as i64)
        .bind(event.event_type.as_str())
        .bind(chrono::DateTime::<chrono::Utc>::from_timestamp_nanos(
            event.occurred_at.nanos(),
        ))
        .bind(order_id_hex)
        .bind(client_id_str)
        .bind(symbol_str)
        .bind(side_str)
        .bind(sqlx::types::Json(event.payload))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn write_kill_switch(
        &self,
        on: bool,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<(), PersistenceError> {
        sqlx::query(
            r#"
            INSERT INTO atlas_kill_switch_history (is_on, actor, reason)
            VALUES ($1, $2, $3)
            "#,
        )
        .bind(on)
        .bind(actor)
        .bind(reason)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn fetch_order_history(
        &self,
        order_id: OrderId,
    ) -> Result<Vec<AuditEvent>, PersistenceError> {
        let order_id_hex = format!("{:016x}", order_id.raw());
        let rows: Vec<(
            i64,
            String,
            chrono::DateTime<chrono::Utc>,
            sqlx::types::Json<serde_json::Value>,
        )> = sqlx::query_as(
            r#"
                SELECT event_seq, event_type, occurred_at, payload
                FROM atlas_order_events
                WHERE order_id_hex = $1
                ORDER BY event_seq ASC
                "#,
        )
        .bind(&order_id_hex)
        .fetch_all(&self.pool)
        .await?;

        // Map rows back to `AuditEvent`. We do not yet round-trip enum metadata
        // through the column; production deployments should normalise that.
        Ok(rows
            .into_iter()
            .map(|(seq, etype, ts, payload)| AuditEvent {
                event_seq: seq as u64,
                event_type: parse_event_type(&etype),
                occurred_at: core_types::Timestamp::from_nanos(
                    ts.timestamp_nanos_opt().unwrap_or(0),
                ),
                order_id,
                client_id: None,
                symbol: None,
                side: None,
                payload: payload.0,
            })
            .collect())
    }
}

fn parse_event_type(s: &str) -> crate::traits::AuditEventType {
    use crate::traits::AuditEventType::*;
    match s {
        "place" => OrderPlaced,
        "reject" => OrderRejected,
        "fill" => OrderFilled,
        "cancel" => OrderCanceled,
        "replace" => OrderReplaced,
        "trade" => Trade,
        _ => OrderPlaced,
    }
}
