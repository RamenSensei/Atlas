//! Inline trading-pair identifier.
//!
//! Stores up to 16 ASCII bytes inline (`[u8; 16]` + `u8` length) for cheap
//! `Copy`, hashing, and use as a `HashMap` key.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{CoreError, Result};

/// Maximum number of ASCII bytes in a [`Symbol`].
pub const SYMBOL_MAX_LEN: usize = 16;

/// Fixed-size trading-pair identifier (up to 16 ASCII bytes).
///
/// `PartialEq`, `Eq`, and `Hash` are implemented manually so that only the
/// active prefix is compared (zero-padding bytes are ignored).
///
/// # Examples
///
/// ```
/// use core_types::Symbol;
/// let s: Symbol = "BTC-USD".parse().unwrap();
/// assert_eq!(s.as_str(), "BTC-USD");
/// ```
#[derive(Clone, Copy)]
pub struct Symbol {
    /// Fixed buffer; unused trailing bytes are zero.
    bytes: [u8; SYMBOL_MAX_LEN],
    /// Number of active bytes (0..=16).
    len: u8,
}

impl Symbol {
    /// Constructs a symbol from a string slice.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::InvalidSymbol`] if `s` is empty, longer than 16
    /// bytes, or contains characters outside `[A-Za-z0-9_./-]`.
    pub fn new(s: &str) -> Result<Self> {
        if s.is_empty() {
            return Err(CoreError::InvalidSymbol {
                reason: "symbol cannot be empty",
            });
        }
        if s.len() > SYMBOL_MAX_LEN {
            return Err(CoreError::InvalidSymbol {
                reason: "symbol too long (max 16 bytes)",
            });
        }
        if !s.bytes().all(is_allowed_symbol_byte) {
            return Err(CoreError::InvalidSymbol {
                reason: "symbol contains illegal characters",
            });
        }

        let mut bytes = [0u8; SYMBOL_MAX_LEN];
        bytes[..s.len()].copy_from_slice(s.as_bytes());
        let len = u8::try_from(s.len()).map_err(|_| CoreError::InvalidSymbol {
            reason: "symbol length must fit in u8",
        })?;

        Ok(Self { bytes, len })
    }

    /// Returns the active byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    /// Returns the symbol as a `&str` (zero copy).
    ///
    /// # Panics
    ///
    /// Panics only if the internal invariant is broken. Values built through
    /// [`Symbol::new`] contain only ASCII bytes and are valid UTF-8.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(self.as_bytes()).expect("symbol must be valid UTF-8 (ASCII)")
    }

    /// Number of active bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    /// Returns `true` if empty. Always `false` for symbols constructed via
    /// [`Symbol::new`].
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Returns true if `b` is in the allowed symbol byte set
/// (`[A-Za-z0-9_./-]`).
#[inline]
fn is_allowed_symbol_byte(b: u8) -> bool {
    matches!(
        b,
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/'
    )
}

impl PartialEq for Symbol {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.as_bytes() == other.as_bytes()
    }
}

impl Eq for Symbol {}

impl Hash for Symbol {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_bytes().hash(state);
    }
}

impl PartialOrd for Symbol {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Symbol {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_bytes().cmp(other.as_bytes())
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Symbol({})", self.as_str())
    }
}

impl FromStr for Symbol {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self> {
        Self::new(s)
    }
}

impl Serialize for Symbol {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Symbol {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Self::new(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn basic() {
        let s = Symbol::new("BTC-USD").unwrap();
        assert_eq!(s.as_str(), "BTC-USD");
        assert_eq!(s.len(), 7);
        assert!(!s.is_empty());
    }

    #[test]
    fn reject_empty() {
        assert!(Symbol::new("").is_err());
    }

    #[test]
    fn reject_too_long() {
        assert!(Symbol::new("AAAAAAAAAAAAAAAAA").is_err());
    }

    #[test]
    fn accept_16_chars() {
        assert!(Symbol::new("ABCDEFGHIJKLMNOP").is_ok());
    }

    #[test]
    fn reject_special_chars() {
        assert!(Symbol::new("BTC USD").is_err());
        assert!(Symbol::new("BTC@USD").is_err());
        assert!(Symbol::new("BTC\nUSD").is_err());
    }

    #[test]
    fn allow_slash_dot() {
        assert!(Symbol::new("USD.JPY").is_ok());
        assert!(Symbol::new("EUR/USD").is_ok());
    }

    #[test]
    fn equality_only_meaningful_bytes() {
        let a = Symbol::new("BTC").unwrap();
        let b = Symbol::new("BTC").unwrap();
        assert_eq!(a, b);

        let c = Symbol::new("ETH").unwrap();
        assert_ne!(a, c);
    }

    #[test]
    fn hash_consistency() {
        use std::collections::HashMap;
        let mut m: HashMap<Symbol, i32> = HashMap::new();
        let a = Symbol::new("BTC-USD").unwrap();
        let b = Symbol::new("BTC-USD").unwrap();
        m.insert(a, 1);
        assert_eq!(m.get(&b), Some(&1));
    }

    #[test]
    fn ord_lexicographic() {
        let a = Symbol::new("AAPL").unwrap();
        let b = Symbol::new("BTC").unwrap();
        assert!(a < b);
    }

    #[test]
    fn serde_json_roundtrip() {
        let s = Symbol::new("BTC-USD").unwrap();
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(j, "\"BTC-USD\"");
        let back: Symbol = serde_json::from_str(&j).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn parse() {
        let s: Symbol = "ETH-USDC".parse().unwrap();
        assert_eq!(s.as_str(), "ETH-USDC");
    }

    #[test]
    fn display_debug() {
        let s = Symbol::new("BTC-USD").unwrap();
        assert_eq!(format!("{s}"), "BTC-USD");
        assert_eq!(format!("{s:?}"), "Symbol(BTC-USD)");
    }

    proptest! {
        #[test]
        fn legal_symbols_roundtrip(s in "[A-Z]{1,16}") {
            let sym = Symbol::new(&s).expect("must accept legal");
            prop_assert_eq!(sym.as_str(), s.as_str());
        }
    }
}
