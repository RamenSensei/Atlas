use thiserror::Error;

/// Errors raised when converting between proto and internal types.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ConvertError {
    /// A field required by business logic is absent.
    ///
    /// In proto3 every message field is optional on the wire, so missing
    /// fields surface here rather than at decode time.
    #[error("missing required field: {0}")]
    MissingField(&'static str),

    /// Field value could not be parsed (e.g. unparseable Price string).
    #[error("invalid field {field}: {reason}")]
    InvalidField {
        /// Field name.
        field: &'static str,
        /// Detail.
        reason: String,
    },

    /// Proto enum value is not a recognized variant (typically UNSPECIFIED).
    #[error("invalid enum value for {0}: {1}")]
    InvalidEnum(&'static str, i32),
}
