//! Errors produced by market data sources.

use thiserror::Error;

/// Error type for market data ingestion.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum MarketDataError {
    /// Connection failure (WebSocket handshake, TLS, DNS).
    #[error("connection error: {0}")]
    Connection(String),

    /// Protocol error (malformed JSON, unknown message type).
    #[error("protocol error: {0}")]
    Protocol(String),

    /// Detected a sequence gap.
    #[error("sequence gap: expected {expected}, got {got}")]
    SequenceGap {
        /// Expected sequence number.
        expected: u64,
        /// Sequence number actually received.
        got: u64,
    },

    /// No message arrived within the heartbeat window.
    #[error("heartbeat timeout after {0:?}")]
    HeartbeatTimeout(std::time::Duration),

    /// JSON deserialization failure.
    #[error("deserialize error: {0}")]
    Deserialize(#[from] serde_json::Error),

    /// I/O error.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// Wrapped error from an underlying transport or adapter.
    #[error("other: {0}")]
    Other(String),
}
