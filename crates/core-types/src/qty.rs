//! Fixed-point [`Qty`] type.
//!
//! Mirrors [`crate::price::Price`] in layout but is a distinct type so that
//! the type system catches argument swaps in `match(price, qty)`-style calls.

use std::fmt;
use std::ops::{Add, AddAssign, Sub, SubAssign};
use std::str::FromStr;

use rust_decimal::prelude::*;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::scale::Scale;

/// Fixed-point quantity stored as a raw `i64`.
///
/// By convention `Qty > 0` is an open order, `Qty == 0` indicates "canceled",
/// and negative values appear only in ledger/position contexts (short).
/// The type itself does not enforce sign; use [`Qty::try_positive`] to assert
/// strict positivity at construction.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
#[repr(transparent)]
pub struct Qty(i64);

impl Qty {
    /// Constructs from raw `i64` units.
    #[must_use]
    #[inline]
    pub const fn new(raw_units: i64) -> Self {
        Self(raw_units)
    }

    /// Zero quantity.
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

    /// Returns the raw `i64`.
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

    /// Returns `true` if negative.
    #[must_use]
    #[inline]
    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    /// Constructor that requires `raw_units > 0`.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::NonPositiveQty`] if `raw_units <= 0`.
    pub const fn try_positive(raw_units: i64) -> Result<Self> {
        if raw_units > 0 {
            Ok(Self(raw_units))
        } else {
            Err(CoreError::NonPositiveQty { raw: raw_units })
        }
    }

    /// Absolute value using `wrapping_abs`.
    #[must_use]
    #[inline]
    pub const fn abs(self) -> Self {
        Self(self.0.wrapping_abs())
    }
}

impl Qty {
    /// Parses a decimal string at the given scale.
    pub fn from_decimal(s: &str, scale: Scale) -> Result<Self> {
        let d = Decimal::from_str(s).map_err(|_| CoreError::InvalidDecimal {
            input: s.to_string(),
        })?;
        Self::from_decimal_value(d, scale)
    }

    /// Constructs from a [`Decimal`] value at the given scale.
    pub fn from_decimal_value(d: Decimal, scale: Scale) -> Result<Self> {
        let factor = Decimal::from(scale.factor());
        let scaled = d * factor;
        if scaled.round_dp(0) != scaled {
            return Err(CoreError::InvalidDecimal {
                input: format!("{d} has more decimals than scale {}", scale.get()),
            });
        }
        let raw = scaled.to_i64().ok_or(CoreError::Overflow {
            context: "Qty::from_decimal_value",
        })?;
        Ok(Self(raw))
    }

    /// Converts to a [`Decimal`] at the given scale.
    #[must_use]
    pub fn to_decimal(self, scale: Scale) -> Decimal {
        (Decimal::from(self.0) / Decimal::from(scale.factor())).normalize()
    }

    /// Formats using the given scale.
    #[must_use]
    pub fn format_with_scale(self, scale: Scale) -> String {
        self.to_decimal(scale).to_string()
    }
}

impl Add for Qty {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self(
            self.0
                .checked_add(rhs.0)
                .expect("Qty addition overflow"),
        )
    }
}

impl Sub for Qty {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self(
            self.0
                .checked_sub(rhs.0)
                .expect("Qty subtraction overflow"),
        )
    }
}

impl AddAssign for Qty {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.0 = self.0.checked_add(rhs.0).expect("Qty += overflow");
    }
}

impl SubAssign for Qty {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.0 = self.0.checked_sub(rhs.0).expect("Qty -= overflow");
    }
}

impl FromStr for Qty {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self> {
        let raw: i64 = s.parse()?;
        Ok(Self(raw))
    }
}

impl fmt::Display for Qty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "qty_raw={}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn zero_and_positive() {
        assert!(Qty::zero().is_zero());
        assert!(Qty::new(1).is_positive());
        assert!(Qty::new(-1).is_negative());
    }

    #[test]
    fn try_positive_ok() {
        assert!(Qty::try_positive(10).is_ok());
    }

    #[test]
    fn try_positive_rejects_zero_and_negative() {
        assert!(Qty::try_positive(0).is_err());
        assert!(Qty::try_positive(-1).is_err());
    }

    #[test]
    fn decimal_roundtrip() {
        let q = Qty::from_decimal("0.5", Scale::new(8)).unwrap();
        assert_eq!(q.raw(), 50_000_000);
        assert_eq!(q.to_decimal(Scale::new(8)).to_string(), "0.5");
    }

    #[test]
    fn arithmetic() {
        let a = Qty::new(10);
        let b = Qty::new(3);
        assert_eq!((a + b).raw(), 13);
        assert_eq!((a - b).raw(), 7);
    }

    #[test]
    fn add_assign_works() {
        let mut q = Qty::new(5);
        q += Qty::new(3);
        assert_eq!(q.raw(), 8);
    }

    proptest! {
        #[test]
        fn add_commutative(a in -1_000_000_i64..1_000_000, b in -1_000_000_i64..1_000_000) {
            prop_assert_eq!(Qty::new(a) + Qty::new(b), Qty::new(b) + Qty::new(a));
        }
    }
}
