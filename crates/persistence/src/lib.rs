// =============================================================================
// crates/persistence/src/lib.rs — persistence layer entry point
// -----------------------------------------------------------------------------
// Provides storage backends used by `order-gateway` and the control plane:
//
//   1. `AuditStore` + Postgres implementation for the order lifecycle audit log
//   2. `FillTimeSeriesStore` + ClickHouse implementation for fill time series
//   3. `InMemoryAudit` / `InMemoryFillTs` mocks for tests
//
// All stores expose `async-trait` interfaces. Errors are typed via
// `thiserror`. Writes are typically dispatched through `spawn_*_writer`
// helpers so the hot path never waits on disk I/O.
// =============================================================================

#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::module_name_repetitions)]

//! # `persistence` — Atlas-MARS persistence layer
//!
//! Two storage families are exposed:
//!
//! - [`AuditStore`] — order audit log backed by Postgres
//! - [`FillTimeSeriesStore`] — fill time series backed by ClickHouse
//!
//! Both have [`InMemoryAudit`] / [`InMemoryFillTs`] implementations for tests
//! and CI runs without external dependencies.

/// ClickHouse implementation.
pub mod clickhouse;
/// Error types.
pub mod error;
/// In-memory implementations (tests).
pub mod memory;
/// Postgres implementation.
pub mod postgres;
/// Trait definitions.
pub mod traits;
/// Background writers that decouple the hot path from storage.
pub mod writer;

pub use clickhouse::{ClickHouseConfig, ClickHouseFillStore};
pub use error::PersistenceError;
pub use memory::{InMemoryAudit, InMemoryFillTs};
pub use postgres::{PostgresAuditStore, PostgresConfig};
pub use traits::{AuditEvent, AuditStore, FillRecord, FillTimeSeriesStore};
pub use writer::{spawn_audit_writer, spawn_fill_writer, AuditWriterHandle, FillWriterHandle};
