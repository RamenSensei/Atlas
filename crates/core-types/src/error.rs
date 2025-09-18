//! Unified error type for `core-types`.

use thiserror::Error;

/// Errors produced by `core-types`.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CoreError {
    /// A decimal string could not be parsed, or its precision exceeds the
    /// target scale.
    #[error("invalid decimal string: {input:?}")]
    InvalidDecimal {
        /// The original input string, retained for diagnostics.
        input: String,
    },

    /// Integer overflow during arithmetic.
    #[error("arithmetic overflow: {context}")]
    Overflow {
        /// Where the overflow occurred.
        context: &'static str,
    },

    /// A value with the wrong `Scale` was supplied.
    #[error("scale mismatch: expected {expected}, got {actual}")]
    ScaleMismatch {
        /// Expected scale.
        expected: u32,
        /// Actual scale.
        actual: u32,
    },

    /// Symbol parse error (empty, too long, or illegal characters).
    #[error("invalid symbol: {reason}")]
    InvalidSymbol {
        /// Description of the violation.
        reason: &'static str,
    },

    /// Negative price encountered where only non-negative is allowed.
    #[error("negative price not allowed")]
    NegativePrice,

    /// Order quantity must be strictly positive.
    #[error("non-positive quantity: {raw}")]
    NonPositiveQty {
        /// The raw value received.
        raw: i64,
    },

    /// Timestamp is zero or otherwise unusable.
    #[error("invalid timestamp")]
    InvalidTimestamp,

    /// Integer parse failure, forwarded via `?` from `std::num::ParseIntError`.
    #[error("integer parse error: {0}")]
    ParseInt(#[from] std::num::ParseIntError),

    /// Integer conversion failure (e.g. `i64` -> `u32`).
    #[error("integer conversion error: {0}")]
    TryFromInt(#[from] std::num::TryFromIntError),
}

/// Convenience alias for `std::result::Result<T, CoreError>`.
pub type Result<T> = std::result::Result<T, CoreError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_decimal_displays_nicely() {
        let e = CoreError::InvalidDecimal {
            input: "abc".to_string(),
        };
        assert_eq!(format!("{e}"), r#"invalid decimal string: "abc""#);
    }

    #[test]
    fn scale_mismatch_displays() {
        let e = CoreError::ScaleMismatch {
            expected: 8,
            actual: 4,
        };
        assert_eq!(format!("{e}"), "scale mismatch: expected 8, got 4");
    }

    #[test]
    fn from_parse_int_via_question_mark() {
        fn parser(s: &str) -> Result<i64> {
            let n: i64 = s.parse()?;
            Ok(n)
        }

        let ok = parser("123").unwrap();
        assert_eq!(ok, 123);

        let err = parser("abc").unwrap_err();
        assert!(matches!(err, CoreError::ParseInt(_)));
    }
}
