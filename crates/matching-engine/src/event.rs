//! Matching engine events: [`Fill`] and [`ExecutionReport`].

use serde::{Deserialize, Serialize};

use core_types::{ExecType, OrderId, Price, Qty, RejectReason, Side, Symbol, Timestamp};

/// A single trade produced by matching.
///
/// The execution price is the maker's resting price.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    /// Globally unique trade id.
    pub trade_id: u64,
    /// Symbol.
    pub symbol: Symbol,
    /// Maker (resting) order id.
    pub maker_order_id: OrderId,
    /// Taker (incoming) order id.
    pub taker_order_id: OrderId,
    /// Taker side.
    pub taker_side: Side,
    /// Execution price (maker's resting price).
    pub price: Price,
    /// Trade quantity.
    pub qty: Qty,
    /// Timestamp.
    pub ts: Timestamp,
}

/// Order lifecycle event, a simplified FIX 35=8 message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionReport {
    /// Report type.
    pub exec_type: ExecType,
    /// Associated order id.
    pub order_id: OrderId,
    /// Symbol.
    pub symbol: Symbol,
    /// Order side.
    pub side: Side,
    /// Cumulative filled quantity.
    pub cumulative_filled: Qty,
    /// Quantity of the most recent fill (zero unless `PartialFill`/`Fill`).
    pub last_fill_qty: Qty,
    /// Price of the most recent fill (if applicable).
    pub last_fill_price: Price,
    /// Remaining open quantity.
    pub remaining: Qty,
    /// Reject reason (present only when `exec_type == Rejected`).
    pub reject_reason: Option<RejectReason>,
    /// Timestamp.
    pub ts: Timestamp,
}

impl ExecutionReport {
    /// Builds an `Accepted` / `New` report.
    #[must_use]
    pub fn accepted(
        order_id: OrderId,
        symbol: Symbol,
        side: Side,
        remaining: Qty,
        ts: Timestamp,
    ) -> Self {
        Self {
            exec_type: ExecType::New,
            order_id,
            symbol,
            side,
            cumulative_filled: Qty::zero(),
            last_fill_qty: Qty::zero(),
            last_fill_price: Price::zero(),
            remaining,
            reject_reason: None,
            ts,
        }
    }

    /// Builds a `Rejected` report.
    #[must_use]
    pub fn rejected(
        order_id: OrderId,
        symbol: Symbol,
        side: Side,
        reason: RejectReason,
        ts: Timestamp,
    ) -> Self {
        Self {
            exec_type: ExecType::Rejected,
            order_id,
            symbol,
            side,
            cumulative_filled: Qty::zero(),
            last_fill_qty: Qty::zero(),
            last_fill_price: Price::zero(),
            remaining: Qty::zero(),
            reject_reason: Some(reason),
            ts,
        }
    }

    /// Builds a `PartialFill` or `Fill` report.
    #[must_use]
    pub fn filled(
        order_id: OrderId,
        symbol: Symbol,
        side: Side,
        cumulative_filled: Qty,
        last_fill_qty: Qty,
        last_fill_price: Price,
        remaining: Qty,
        is_complete: bool,
        ts: Timestamp,
    ) -> Self {
        Self {
            exec_type: if is_complete {
                ExecType::Fill
            } else {
                ExecType::PartialFill
            },
            order_id,
            symbol,
            side,
            cumulative_filled,
            last_fill_qty,
            last_fill_price,
            remaining,
            reject_reason: None,
            ts,
        }
    }

    /// Builds a `Canceled` report.
    #[must_use]
    pub fn canceled(
        order_id: OrderId,
        symbol: Symbol,
        side: Side,
        remaining: Qty,
        ts: Timestamp,
    ) -> Self {
        Self {
            exec_type: ExecType::Canceled,
            order_id,
            symbol,
            side,
            cumulative_filled: Qty::zero(),
            last_fill_qty: Qty::zero(),
            last_fill_price: Price::zero(),
            remaining,
            reject_reason: None,
            ts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym() -> Symbol {
        Symbol::new("BTC-USD").unwrap()
    }

    #[test]
    fn accepted_report() {
        let er = ExecutionReport::accepted(
            OrderId::from_raw(1),
            sym(),
            Side::Buy,
            Qty::new(10),
            Timestamp::zero(),
        );
        assert_eq!(er.exec_type, ExecType::New);
        assert_eq!(er.remaining, Qty::new(10));
    }

    #[test]
    fn filled_report() {
        let er = ExecutionReport::filled(
            OrderId::from_raw(1),
            sym(),
            Side::Buy,
            Qty::new(10),
            Qty::new(10),
            Price::new(100),
            Qty::zero(),
            true,
            Timestamp::zero(),
        );
        assert_eq!(er.exec_type, ExecType::Fill);
        assert!(er.remaining.is_zero());
    }
}
