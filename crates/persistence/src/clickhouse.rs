// =============================================================================
// crates/persistence/src/clickhouse.rs — ClickHouse time-series writer
// -----------------------------------------------------------------------------
// Sends INSERTs directly to ClickHouse over HTTP (port 8123) using `reqwest`,
// avoiding the heavier `clickhouse-rs` dependency tree.
//
// We use the `JSONEachRow` format (one JSON object per line). It is the
// simplest format to drive from `serde` while keeping schema semantics clear.
//
// Wire shape:
//   POST /?query=INSERT+INTO+fill_events+FORMAT+JSONEachRow
//   body: one JSON object per line
// =============================================================================

use async_trait::async_trait;
use serde::Serialize;
use tracing::{debug, info};

use crate::error::PersistenceError;
use crate::traits::{FillRecord, FillTimeSeriesStore};

// =============================================================================
// Configuration
// =============================================================================

/// Connection settings for ClickHouse.
#[derive(Debug, Clone)]
pub struct ClickHouseConfig {
    /// HTTP base URL, for example `http://localhost:8123`.
    pub url: String,
    /// Database name.
    pub database: String,
    /// Username.
    pub user: String,
    /// Password.
    pub password: String,
}

impl Default for ClickHouseConfig {
    fn default() -> Self {
        Self {
            url: "http://localhost:8123".into(),
            database: "atlas".into(),
            user: "atlas".into(),
            password: "atlas_dev_password".into(),
        }
    }
}

// =============================================================================
// ClickHouseFillStore
// =============================================================================

/// ClickHouse-backed [`FillTimeSeriesStore`].
pub struct ClickHouseFillStore {
    client: reqwest::Client,
    cfg: ClickHouseConfig,
}

impl ClickHouseFillStore {
    /// Connects and runs `ensure_schema()` to create the required tables.
    pub async fn new(cfg: ClickHouseConfig) -> Result<Self, PersistenceError> {
        let client = reqwest::Client::builder()
            .pool_max_idle_per_host(8)
            .timeout(std::time::Duration::from_secs(10))
            .build()?;
        let s = Self { client, cfg };
        s.ensure_schema().await?;
        info!(url = %s.cfg.url, db = %s.cfg.database, "ClickHouseFillStore connected");
        Ok(s)
    }

    /// Executes an arbitrary SQL statement (used for schema setup).
    async fn exec_sql(&self, sql: &str) -> Result<(), PersistenceError> {
        let resp = self
            .client
            .post(&self.cfg.url)
            .basic_auth(&self.cfg.user, Some(&self.cfg.password))
            .query(&[("database", &self.cfg.database)])
            .body(sql.to_string())
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(PersistenceError::ClickHouseBadStatus {
                code: status.as_u16(),
                body,
            });
        }
        Ok(())
    }

    /// Applies the bundled schema files. ClickHouse cannot execute multiple
    /// statements in a single request, so we split them out manually.
    async fn ensure_schema(&self) -> Result<(), PersistenceError> {
        self.exec_sql(&format!(
            "CREATE DATABASE IF NOT EXISTS {}",
            self.cfg.database
        ))
        .await?;

        let stmts = [
            include_str!("../migrations/clickhouse_fill_events.sql"),
            include_str!("../migrations/clickhouse_fill_minute_agg.sql"),
            include_str!("../migrations/clickhouse_mv_fill_minute_agg.sql"),
        ];
        for s in stmts {
            self.exec_sql(s).await?;
        }
        Ok(())
    }
}

// =============================================================================
// FillTimeSeriesStore impl
// =============================================================================

/// Wire row shape serialized as one JSONEachRow line per fill.
#[derive(Debug, Serialize)]
struct WireRow<'a> {
    trade_id: u64,
    symbol: &'a str,
    maker_order_id: u64,
    taker_order_id: u64,
    taker_side: &'a str,
    price_raw: i64,
    qty_raw: i64,
    /// ClickHouse `DateTime64(9)` accepts a numeric nanosecond epoch; we
    /// serialize the raw `i64`.
    ts: i64,
}

#[async_trait]
impl FillTimeSeriesStore for ClickHouseFillStore {
    async fn write_batch(&self, fills: &[FillRecord]) -> Result<(), PersistenceError> {
        if fills.is_empty() {
            return Ok(());
        }
        let mut body = String::with_capacity(fills.len() * 128);
        for f in fills {
            let row = WireRow {
                trade_id: f.trade_id,
                symbol: &f.symbol,
                maker_order_id: f.maker_order_id,
                taker_order_id: f.taker_order_id,
                taker_side: &f.taker_side,
                price_raw: f.price_raw,
                qty_raw: f.qty_raw,
                ts: f.ts_nanos,
            };
            let line = serde_json::to_string(&row)?;
            body.push_str(&line);
            body.push('\n');
        }

        let resp = self
            .client
            .post(&self.cfg.url)
            .basic_auth(&self.cfg.user, Some(&self.cfg.password))
            .query(&[
                ("database", self.cfg.database.as_str()),
                ("query", "INSERT INTO fill_events FORMAT JSONEachRow"),
            ])
            .body(body)
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(PersistenceError::ClickHouseBadStatus {
                code: status.as_u16(),
                body,
            });
        }
        debug!(count = fills.len(), "clickhouse fills inserted");
        Ok(())
    }
}
