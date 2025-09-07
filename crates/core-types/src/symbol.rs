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

        Ok(Self {
            bytes,
            len: s.len() as u8,
        })
    }

    /// Returns the active byte slice.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    /// Returns the symbol as a `&str` (zero copy).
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
