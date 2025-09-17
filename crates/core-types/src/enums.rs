//! Order/trade enumerations: `Side`, `OrderType`, `TimeInForce`, `RejectReason`,
//! `ExecType`. All enums are `#[repr(u8)]` and `Copy`, suitable for use as
//! array indices and on hot paths.

use serde::{Deserialize, Serialize};

/// Order side.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
#[repr(u8)]
pub enum Side {
    /// Buy (bid).
    Buy = 0,
    /// Sell (ask).
    Sell = 1,
}

impl Side {
    /// Returns the opposite side.
    #[must_use]
    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Buy => Self::Sell,
            Self::Sell => Self::Buy,
        }
    }

    /// Returns the side as a `0`/`1` index, suitable for `[bids, asks]` arrays.
    #[must_use]
    #[inline]
    pub const fn as_index(self) -> usize {
        self as usize
    }

    /// Returns the FIX tag 54 character: `'B'` for Buy, `'S'` for Sell.
    #[must_use]
    #[inline]
    pub const fn as_char(self) -> char {
        match self {
            Self::Buy => 'B',
            Self::Sell => 'S',
        }
    }
}

impl std::fmt::Display for Side {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        })
    }
}

/// Order type (FIX tag 40).
///
/// | Variant     | Behavior                                                       |
/// | ----------- | -------------------------------------------------------------- |
/// | `Limit`     | Resting limit order at a specified price.                       |
/// | `Market`    | Immediate execution at the best available price.                |
/// | `Ioc`       | Immediate-or-Cancel: unfilled remainder is canceled.            |
/// | `Fok`       | Fill-or-Kill: must fill in full or be canceled entirely.        |
/// | `PostOnly`  | Maker only; rejected if it would cross the book.                |
/// | `StopLimit` | Becomes a limit order once `stop_price` is touched.             |
/// | `StopMarket`| Becomes a market order once `stop_price` is touched.            |
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize,
)]
#[repr(u8)]
pub enum OrderType {
    /// Limit order.
    Limit = 0,
    /// Market order.
    Market = 1,
    /// Immediate-or-Cancel.
    Ioc = 2,
    /// Fill-or-Kill.
    Fok = 3,
    /// Maker only.
    PostOnly = 4,
    /// Stop-limit.
    StopLimit = 5,
    /// Stop-market.
    StopMarket = 6,
}

impl std::fmt::Display for OrderType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Limit => "limit",
            Self::Market => "market",
            Self::Ioc => "ioc",
            Self::Fok => "fok",
            Self::PostOnly => "post_only",
            Self::StopLimit => "stop_limit",
            Self::StopMarket => "stop_market",
        };
        f.write_str(s)
    }
}

/// Time in force (FIX tag 59).
///
/// | Variant | Behavior                                                |
/// | ------- | ------------------------------------------------------- |
/// | `Gtc`   | Good-Til-Cancel (default).                              |
/// | `Day`   | Day order; canceled at session close.                   |
/// | `Ioc`   | Immediate-or-Cancel.                                    |
/// | `Fok`   | Fill-or-Kill.                                           |
/// | `Gtd`   | Good-Til-Date; requires an `expire_at` on the order.    |
/// | `Opg`   | At-the-opening.                                         |
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default,
)]
#[repr(u8)]
pub enum TimeInForce {
    /// Good-Til-Cancel (default).
    #[default]
    Gtc = 0,
    /// Day order.
    Day = 1,
    /// Immediate-or-Cancel.
    Ioc = 2,
    /// Fill-or-Kill.
    Fok = 3,
    /// Good-Til-Date.
    Gtd = 4,
    /// At-the-opening.
    Opg = 5,
}

/// Reason an order was rejected.
///
/// Enumerated so dashboards can aggregate reject counts by reason.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize,
)]
#[non_exhaustive]
pub enum RejectReason {
    /// Price is not on the allowed tick grid.
    InvalidTickSize,
    /// Quantity below `min_qty`.
    QtyTooSmall,
    /// Quantity above `max_qty`.
    QtyTooLarge,
    /// Price outside fat-finger band.
    PriceOutOfBand,
    /// Risk: `max_notional` exceeded.
    OverMaxNotional,
    /// Risk: `max_position` exceeded.
    OverMaxPosition,
    /// Risk: `daily_loss_limit` exceeded.
    DailyLossExceeded,
    /// Risk: kill switch is active.
    KillSwitchActive,
    /// `PostOnly` order would cross the book.
    PostOnlyWouldCross,
    /// Self-trade prevention triggered.
    SelfTradePrevented,
    /// Unknown symbol.
    UnknownSymbol,
    /// Duplicate `client_order_id`.
    DuplicateClientOrderId,
    /// Internal server error.
    InternalError,
}

/// Execution report type, a simplified subset of FIX tag 150.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize,
)]
#[non_exhaustive]
pub enum ExecType {
    /// Order accepted and resting on book.
    New,
    /// Order rejected.
    Rejected,
    /// Partial fill.
    PartialFill,
    /// Complete fill.
    Fill,
    /// Order canceled.
    Canceled,
    /// Order replaced (cancel/replace).
    Replaced,
    /// Order expired.
    Expired,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_opposite() {
        assert_eq!(Side::Buy.opposite(), Side::Sell);
        assert_eq!(Side::Sell.opposite(), Side::Buy);
    }

    #[test]
    fn side_as_index() {
        assert_eq!(Side::Buy.as_index(), 0);
        assert_eq!(Side::Sell.as_index(), 1);
    }

    #[test]
    fn side_as_char_fix() {
        assert_eq!(Side::Buy.as_char(), 'B');
        assert_eq!(Side::Sell.as_char(), 'S');
    }

    #[test]
    fn side_display() {
        assert_eq!(format!("{}", Side::Buy), "buy");
        assert_eq!(format!("{}", Side::Sell), "sell");
    }

    #[test]
    fn order_type_serde() {
        let t = OrderType::Limit;
        let j = serde_json::to_string(&t).unwrap();
        assert_eq!(j, "\"Limit\"");
    }

    #[test]
    fn tif_default_is_gtc() {
        let t: TimeInForce = Default::default();
        assert_eq!(t, TimeInForce::Gtc);
    }

    #[test]
    fn reject_reason_eq() {
        let a = RejectReason::OverMaxNotional;
        let b = RejectReason::OverMaxNotional;
        assert_eq!(a, b);
    }
}
