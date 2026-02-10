// =============================================================================
// crates/persistence/src/error.rs
// =============================================================================

use thiserror::Error;

/// Errors produced by the `persistence` crate.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum PersistenceError {
    /// Underlying Postgres error.
    #[error("postgres: {0}")]
    Postgres(#[from] sqlx::Error),

    /// HTTP transport error (used by the ClickHouse client).
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),

    /// ClickHouse returned a non-success status code.
    #[error("clickhouse status {code}: {body}")]
    ClickHouseBadStatus {
        /// HTTP status code.
        code: u16,
        /// Response body snippet.
        body: String,
    },

    /// Serialization failure.
    #[error("serde: {0}")]
    Serde(#[from] serde_json::Error),

    /// The background writer channel is closed.
    #[error("writer channel closed")]
    ChannelClosed,

    /// Generic configuration error.
    #[error("config: {0}")]
    Config(String),
}
