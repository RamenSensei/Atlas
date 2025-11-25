use thiserror::Error;

/// Errors produced by FIX encoding/decoding and session handling.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum FixError {
    /// Malformed wire data (unparseable, missing required header, etc.).
    #[error("malformed FIX: {0}")]
    Malformed(String),

    /// CheckSum mismatch.
    #[error("checksum mismatch: expected {expected:03}, got {got:03}")]
    BadChecksum {
        /// Computed checksum.
        expected: u8,
        /// Checksum carried on the wire.
        got: u8,
    },

    /// BodyLength mismatch.
    #[error("body length mismatch: expected {expected}, got {got}")]
    BadBodyLength {
        /// Computed body length.
        expected: usize,
        /// BodyLength carried on the wire.
        got: usize,
    },

    /// Missing required tag.
    #[error("missing required tag: {0}")]
    MissingTag(u32),

    /// Field value could not be parsed as the expected type.
    #[error("invalid value for tag {tag}: {value}")]
    InvalidValue {
        /// Tag.
        tag: u32,
        /// Raw value string.
        value: String,
    },

    /// Session-level error.
    #[error("session error: {0}")]
    Session(String),
}
