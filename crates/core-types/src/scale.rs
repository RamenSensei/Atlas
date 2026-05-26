//! Fixed-point scale configuration.
//!
//! Atlas-MARS uses `i64` raw units with the decimal scale carried out-of-band
//! (typically as part of each symbol's metadata). See ADR-0003.

use serde::{Deserialize, Serialize};

/// Default crypto-friendly price scale (`1e-8`).
///
/// At scale 8, the maximum representable price is ~$9.2 × 10^10 (`i64::MAX` / 1e8).
pub const DEFAULT_PRICE_SCALE: u32 = 8;

/// Default quantity scale; matches `DEFAULT_PRICE_SCALE` so `price * qty`
/// can be rescaled symmetrically.
pub const DEFAULT_QTY_SCALE: u32 = 8;

/// `10^8`, the scale-8 multiplier.
pub const SCALE_FACTOR_8: i64 = 100_000_000;

/// `10^4`, the scale-4 multiplier (legacy equity precision).
pub const SCALE_FACTOR_4: i64 = 10_000;

/// Number of decimal places for a fixed-point value.
///
/// Wrapping `u32` so call sites read clearly and the value cannot be confused
/// with other unrelated integers.
///
/// # Examples
///
/// ```
/// use core_types::scale::Scale;
/// let s = Scale::new(8);
/// assert_eq!(s.factor(), 100_000_000);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Scale(u32);

impl Scale {
    /// Constructs a `Scale`.
    ///
    /// # Panics
    ///
    /// Panics if `scale > 18`, which would overflow an `i64` factor.
    #[must_use]
    pub const fn new(scale: u32) -> Self {
        assert!(scale <= 18, "scale must be <= 18 to fit in i64");
        Self(scale)
    }

    /// Returns the inner `u32`.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Returns `10^scale`, the multiplier between human and raw units.
    #[must_use]
    pub const fn factor(self) -> i64 {
        10_i64.pow(self.0)
    }
}

/// Per-symbol precision configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScaleConfig {
    /// Price scale.
    pub price: Scale,
    /// Quantity scale.
    pub qty: Scale,
}

impl ScaleConfig {
    /// Constructs a `ScaleConfig`.
    #[must_use]
    pub const fn new(price: Scale, qty: Scale) -> Self {
        Self { price, qty }
    }

    /// Crypto default: `(8, 8)`.
    #[must_use]
    pub const fn default_crypto() -> Self {
        Self::new(
            Scale::new(DEFAULT_PRICE_SCALE),
            Scale::new(DEFAULT_QTY_SCALE),
        )
    }

    /// Equities default: price scale 4, integer quantity.
    #[must_use]
    pub const fn default_equities() -> Self {
        Self::new(Scale::new(4), Scale::new(0))
    }
}

impl Default for ScaleConfig {
    fn default() -> Self {
        Self::default_crypto()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_factor_8() {
        let s = Scale::new(8);
        assert_eq!(s.get(), 8);
        assert_eq!(s.factor(), 100_000_000);
    }

    #[test]
    fn scale_factor_0_is_one() {
        let s = Scale::new(0);
        assert_eq!(s.factor(), 1);
    }

    #[test]
    fn scale_factor_4_equities() {
        assert_eq!(Scale::new(4).factor(), 10_000);
    }

    #[test]
    #[should_panic(expected = "scale must be <= 18")]
    fn scale_too_large_panics() {
        let _ = Scale::new(19);
    }

    #[test]
    fn scale_config_default_is_crypto() {
        let cfg = ScaleConfig::default();
        assert_eq!(cfg.price, Scale::new(8));
        assert_eq!(cfg.qty, Scale::new(8));
    }

    #[test]
    fn scale_config_equities() {
        let cfg = ScaleConfig::default_equities();
        assert_eq!(cfg.price.get(), 4);
        assert_eq!(cfg.qty.get(), 0);
    }

    #[test]
    fn scale_serde_transparent() {
        let s = Scale::new(8);
        let json = serde_json::to_string(&s).expect("serialize");
        assert_eq!(json, "8");

        let back: Scale = serde_json::from_str("8").expect("deserialize");
        assert_eq!(back, s);
    }
}
