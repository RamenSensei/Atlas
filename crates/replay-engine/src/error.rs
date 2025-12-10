use thiserror::Error;

/// Errors produced by replay and event-log operations.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ReplayError {
    /// Underlying IO error.
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    /// Bincode serialize/deserialize failure.
    #[error("serde: {0}")]
    Serde(String),

    /// A sequence gap was detected.
    #[error("seq gap: expected {expected}, got {got}")]
    SeqGap {
        /// Expected seq.
        expected: u64,
        /// Observed seq.
        got: u64,
    },

    /// Event log corrupted (checksum mismatch or truncated record).
    #[error("corrupted event log: {0}")]
    Corrupted(String),

    /// Replay produced a final state that does not match the expected hash.
    #[error("replay state mismatch")]
    StateMismatch,
}

impl From<bincode::Error> for ReplayError {
    fn from(e: bincode::Error) -> Self {
        Self::Serde(e.to_string())
    }
}
