//! Fixed-point [`Price`] type and arithmetic.
//!
//! [`Price`] wraps a raw `i64` representing `value * 10^scale`. The scale is
//! supplied externally (typically from the symbol's [`Scale`] config) so that
//! collections of mixed-scale prices remain a single concrete type.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

use rust_decimal::prelude::*;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::scale::Scale;

/// Fixed-point price stored as a raw `i64`.
///
/// `Price(raw_units)` holds the integer `value * 10^scale`. The scale itself
/// is not part of the type and must be supplied by the caller when converting
/// to or from a human-readable form.
///
/// | Value | Scale | Raw units |
/// |-------|-------|-----------|
/// | $50,000.12345678 | 8 | 5_000_012_345_678 |
/// | $100 | 8 | 10_000_000_000 |
/// | $0.01 | 8 | 1_000_000 |
///
/// `#[repr(transparent)]` guarantees the same layout as `i64`, making
/// `Vec<Price>` ABI-compatible with `Vec<i64>`.
///
/// # Examples
///
/// ```
/// use core_types::{Price, scale::Scale};
///
/// let p = Price::new(5_000_012_345_678);
/// let q = Price::from_decimal("50000.12345678", Scale::new(8)).unwrap();
/// assert_eq!(p, q);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
#[repr(transparent)]
pub struct Price(i64);

impl Price {
    /// Constructs a `Price` from raw `i64` units.
    ///
    /// Low-level constructor; the caller is responsible for matching the
    /// intended `Scale`. Prefer [`Price::from_decimal`] for user input.
    #[must_use]
    #[inline]
    pub const fn new(raw_units: i64) -> Self {
        Self(raw_units)
    }

    /// Zero price.
    #[must_use]
    #[inline]
    pub const fn zero() -> Self {
        Self(0)
    }

    /// `i64::MAX` sentinel.
    #[must_use]
    #[inline]
    pub const fn max() -> Self {
        Self(i64::MAX)
    }

    /// `i64::MIN` sentinel.
    #[must_use]
    #[inline]
    pub const fn min() -> Self {
        Self(i64::MIN)
    }

    /// Returns the raw `i64` units.
    #[must_use]
    #[inline]
    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Returns `true` if zero.
    #[must_use]
    #[inline]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if strictly positive.
    #[must_use]
    #[inline]
    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }

    /// Absolute value using `wrapping_abs` (returns `i64::MIN` unchanged
    /// rather than panicking).
    #[must_use]
    #[inline]
    pub const fn abs(self) -> Self {
        Self(self.0.wrapping_abs())
    }
}

impl Price {
    /// Parses a decimal string with the given scale.
    ///
    /// # Errors
    ///
    /// - [`CoreError::InvalidDecimal`] if the string is malformed or has more
    ///   fractional digits than `scale`.
    /// - [`CoreError::Overflow`] if the scaled value does not fit in `i64`.
    pub fn from_decimal(s: &str, scale: Scale) -> Result<Self> {
        let d = Decimal::from_str(s).map_err(|_| CoreError::InvalidDecimal {
            input: s.to_string(),
        })?;
        Self::from_decimal_value(d, scale)
    }

    /// Constructs from an existing [`Decimal`] value at the given scale.
    pub fn from_decimal_value(d: Decimal, scale: Scale) -> Result<Self> {
        let factor = scale.factor();
        let factor_dec = Decimal::from(factor);
        let scaled = d * factor_dec;

        if scaled.round_dp(0) != scaled {
            return Err(CoreError::InvalidDecimal {
                input: format!("{d} has more decimals than scale {}", scale.get()),
            });
        }

        let raw = scaled.to_i64().ok_or(CoreError::Overflow {
            context: "Price::from_decimal_value",
        })?;

        Ok(Self(raw))
    }

    /// Converts to a [`Decimal`] at the given scale, with trailing zeros
    /// normalized away.
    #[must_use]
    pub fn to_decimal(self, scale: Scale) -> Decimal {
        (Decimal::from(self.0) / Decimal::from(scale.factor())).normalize()
    }

    /// Formats the price using the given scale, trimming trailing zeros.
    #[must_use]
    pub fn format_with_scale(self, scale: Scale) -> String {
        self.to_decimal(scale).normalize().to_string()
    }
}

impl Add for Price {
    type Output = Self;

    /// Adds two prices, panicking on overflow.
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(
            self.0
                .checked_add(rhs.0)
                .expect("Price addition overflow"),
        )
    }
}

impl Sub for Price {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(
            self.0
                .checked_sub(rhs.0)
                .expect("Price subtraction overflow"),
        )
    }
}

impl Neg for Price {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self(self.0.checked_neg().expect("Price negation overflow"))
    }
}

impl AddAssign for Price {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 = self
            .0
            .checked_add(rhs.0)
            .expect("Price += overflow");
    }
}

impl SubAssign for Price {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 = self
            .0
            .checked_sub(rhs.0)
            .expect("Price -= overflow");
    }
}

impl std::ops::Mul<i64> for Price {
    type Output = Self;
    /// Scales `Price` by an integer factor. Use a dedicated `Price * Qty`
    /// helper for notional calculations (which require rescaling).
    #[inline]
    fn mul(self, rhs: i64) -> Self {
        Self(
            self.0
                .checked_mul(rhs)
                .expect("Price * i64 overflow"),
        )
    }
}

impl FromStr for Price {
    type Err = CoreError;

    /// Parses a string as raw `i64` units. For human decimal strings use
    /// [`Price::from_decimal`].
    fn from_str(s: &str) -> Result<Self> {
        let raw: i64 = s.parse()?;
        Ok(Self(raw))
    }
}

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // No scale context available; emit the raw value with a prefix.
        write!(f, "raw={}", self.0)
    }
}

impl Price {
    /// Three-way comparison.
    #[inline]
    #[must_use]
    pub fn cmp_to(self, other: Self) -> Ordering {
        self.0.cmp(&other.0)
    }

    /// Returns the smaller of two prices.
    #[inline]
    #[must_use]
    pub fn min_of(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }

    /// Returns the larger of two prices.
    #[inline]
    #[must_use]
    pub fn max_of(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }
}
