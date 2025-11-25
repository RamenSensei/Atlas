//! Conversions between internal strongly-typed values and the
//! prost-generated protobuf types.
//!
//! Generated types are plain data containers (`i32`/`String`/`Vec`),
//! whereas business code uses strong types (`Price`/`Qty`/`Symbol`/enum
//! `Side`). Hand-written `From`/`TryFrom` impls bridge the two: outgoing
//! (Rust → proto) is infallible, incoming (proto → Rust) uses `TryFrom`
//! because string parsing can fail.

use core_types::{
    ClientOrderId, ExecType, OrderId, OrderType, Price, Qty, RejectReason, Scale, Side, Symbol,
    TimeInForce, Timestamp,
};
use matching_engine::{ExecutionReport, Fill, Order, OrderState};

use crate::error::ConvertError;
use crate::v1 as pb;

fn req<T>(field: &'static str, value: Option<T>) -> Result<T, ConvertError> {
    value.ok_or(ConvertError::MissingField(field))
}

// ── Price ────────────────────────────────────────────────────────────────────

impl From<Price> for pb::Price {
    fn from(p: Price) -> Self {
        pb::Price {
            // Default scale=8 string; callers needing a different scale
            // must convert manually.
            value: p.format_with_scale(Scale::new(8)),
        }
    }
}

impl TryFrom<pb::Price> for Price {
    type Error = ConvertError;
    fn try_from(p: pb::Price) -> Result<Self, ConvertError> {
        Price::from_decimal(&p.value, Scale::new(8)).map_err(|e| ConvertError::InvalidField {
            field: "price",
            reason: e.to_string(),
        })
    }
}

// ── Qty ──────────────────────────────────────────────────────────────────────

impl From<Qty> for pb::Qty {
    fn from(q: Qty) -> Self {
        pb::Qty {
            value: q.format_with_scale(Scale::new(8)),
        }
    }
}

impl TryFrom<pb::Qty> for Qty {
    type Error = ConvertError;
    fn try_from(q: pb::Qty) -> Result<Self, ConvertError> {
        Qty::from_decimal(&q.value, Scale::new(8)).map_err(|e| ConvertError::InvalidField {
            field: "qty",
            reason: e.to_string(),
        })
    }
}

// ── Symbol ───────────────────────────────────────────────────────────────────

impl From<Symbol> for pb::Symbol {
    fn from(s: Symbol) -> Self {
        pb::Symbol {
            value: s.to_string(),
        }
    }
}

impl TryFrom<pb::Symbol> for Symbol {
    type Error = ConvertError;
    fn try_from(s: pb::Symbol) -> Result<Self, ConvertError> {
        Symbol::new(&s.value).map_err(|e| ConvertError::InvalidField {
            field: "symbol",
            reason: e.to_string(),
        })
    }
}

// ── ClientOrderId ────────────────────────────────────────────────────────────

impl From<ClientOrderId> for pb::ClientOrderId {
    fn from(c: ClientOrderId) -> Self {
        pb::ClientOrderId {
            value: c.to_string(),
        }
    }
}

impl TryFrom<pb::ClientOrderId> for ClientOrderId {
    type Error = ConvertError;
    fn try_from(c: pb::ClientOrderId) -> Result<Self, ConvertError> {
        ClientOrderId::new(&c.value).map_err(|e| ConvertError::InvalidField {
            field: "client_id",
            reason: e.to_string(),
        })
    }
}

// ── OrderId ──────────────────────────────────────────────────────────────────

impl From<OrderId> for pb::OrderId {
    fn from(o: OrderId) -> Self {
        pb::OrderId { raw: o.raw() }
    }
}

impl From<pb::OrderId> for OrderId {
    fn from(o: pb::OrderId) -> Self {
        OrderId::from_raw(o.raw)
    }
}

// ── Timestamp ────────────────────────────────────────────────────────────────

impl From<Timestamp> for pb::Timestamp {
    fn from(t: Timestamp) -> Self {
        pb::Timestamp { nanos: t.nanos() }
    }
}

impl From<pb::Timestamp> for Timestamp {
    fn from(t: pb::Timestamp) -> Self {
        Timestamp::from_nanos(t.nanos)
    }
}

// ── Enums ────────────────────────────────────────────────────────────────────
// proto enums compile to both an i32 representation and a generated enum
// (`pb::Side::Buy`, ...). These impls accept the typed form; the i32 form
// is converted at message boundaries.

impl From<Side> for pb::Side {
    fn from(s: Side) -> Self {
        match s {
            Side::Buy => pb::Side::Buy,
            Side::Sell => pb::Side::Sell,
        }
    }
}

impl TryFrom<pb::Side> for Side {
    type Error = ConvertError;
    fn try_from(s: pb::Side) -> Result<Self, ConvertError> {
        match s {
            pb::Side::Buy => Ok(Side::Buy),
            pb::Side::Sell => Ok(Side::Sell),
            other => Err(ConvertError::InvalidEnum("side", other as i32)),
        }
    }
}

impl From<OrderType> for pb::OrderType {
    fn from(t: OrderType) -> Self {
        match t {
            OrderType::Limit => pb::OrderType::Limit,
            OrderType::Market => pb::OrderType::Market,
            OrderType::Ioc => pb::OrderType::Ioc,
            OrderType::Fok => pb::OrderType::Fok,
            OrderType::PostOnly => pb::OrderType::PostOnly,
            OrderType::StopLimit => pb::OrderType::StopLimit,
            OrderType::StopMarket => pb::OrderType::StopMarket,
        }
    }
}

impl TryFrom<pb::OrderType> for OrderType {
    type Error = ConvertError;
    fn try_from(t: pb::OrderType) -> Result<Self, ConvertError> {
        match t {
            pb::OrderType::Limit => Ok(OrderType::Limit),
            pb::OrderType::Market => Ok(OrderType::Market),
            pb::OrderType::Ioc => Ok(OrderType::Ioc),
            pb::OrderType::Fok => Ok(OrderType::Fok),
            pb::OrderType::PostOnly => Ok(OrderType::PostOnly),
            pb::OrderType::StopLimit => Ok(OrderType::StopLimit),
            pb::OrderType::StopMarket => Ok(OrderType::StopMarket),
            other => Err(ConvertError::InvalidEnum("order_type", other as i32)),
        }
    }
}

impl From<TimeInForce> for pb::TimeInForce {
    fn from(t: TimeInForce) -> Self {
        match t {
            TimeInForce::Gtc => pb::TimeInForce::Gtc,
            TimeInForce::Day => pb::TimeInForce::Day,
            TimeInForce::Ioc => pb::TimeInForce::Ioc,
            TimeInForce::Fok => pb::TimeInForce::Fok,
            TimeInForce::Gtd => pb::TimeInForce::Gtd,
            TimeInForce::Opg => pb::TimeInForce::Opg,
        }
    }
}

impl TryFrom<pb::TimeInForce> for TimeInForce {
    type Error = ConvertError;
    fn try_from(t: pb::TimeInForce) -> Result<Self, ConvertError> {
        match t {
            pb::TimeInForce::Gtc => Ok(TimeInForce::Gtc),
            pb::TimeInForce::Day => Ok(TimeInForce::Day),
            pb::TimeInForce::Ioc => Ok(TimeInForce::Ioc),
            pb::TimeInForce::Fok => Ok(TimeInForce::Fok),
            pb::TimeInForce::Gtd => Ok(TimeInForce::Gtd),
            pb::TimeInForce::Opg => Ok(TimeInForce::Opg),
            other => Err(ConvertError::InvalidEnum("tif", other as i32)),
        }
    }
}

impl From<ExecType> for pb::ExecType {
    fn from(t: ExecType) -> Self {
        match t {
            ExecType::New => pb::ExecType::New,
            ExecType::PartialFill => pb::ExecType::PartialFill,
            ExecType::Fill => pb::ExecType::Fill,
            ExecType::Canceled => pb::ExecType::Canceled,
            ExecType::Replaced => pb::ExecType::Replaced,
            ExecType::Rejected => pb::ExecType::Rejected,
            ExecType::Expired => pb::ExecType::Expired,
            // non_exhaustive fallback.
            _ => pb::ExecType::Unspecified,
        }
    }
}

impl From<RejectReason> for pb::RejectReason {
    fn from(r: RejectReason) -> Self {
        match r {
            RejectReason::InvalidTickSize => pb::RejectReason::InvalidTickSize,
            RejectReason::QtyTooSmall => pb::RejectReason::QtyTooSmall,
            RejectReason::QtyTooLarge => pb::RejectReason::QtyTooLarge,
            RejectReason::PriceOutOfBand => pb::RejectReason::PriceOutOfBand,
            RejectReason::OverMaxNotional => pb::RejectReason::OverMaxNotional,
            RejectReason::OverMaxPosition => pb::RejectReason::OverMaxPosition,
            RejectReason::DailyLossExceeded => pb::RejectReason::DailyLossExceeded,
            RejectReason::KillSwitchActive => pb::RejectReason::KillSwitchActive,
            RejectReason::PostOnlyWouldCross => pb::RejectReason::PostOnlyWouldCross,
            RejectReason::SelfTradePrevented => pb::RejectReason::SelfTradePrevented,
            RejectReason::UnknownSymbol => pb::RejectReason::UnknownSymbol,
            RejectReason::DuplicateClientOrderId => pb::RejectReason::DuplicateClientOrderId,
            RejectReason::InternalError => pb::RejectReason::InternalError,
            _ => pb::RejectReason::Unspecified,
        }
    }
}

// ── Order ────────────────────────────────────────────────────────────────────

impl From<Order> for pb::Order {
    fn from(o: Order) -> Self {
        pb::Order {
            id: Some(o.id.into()),
            client_id: Some(o.client_id.into()),
            symbol: Some(o.symbol.into()),
            side: pb::Side::from(o.side) as i32,
            order_type: pb::OrderType::from(o.order_type) as i32,
            tif: pb::TimeInForce::from(o.tif) as i32,
            price: Some(o.price.into()),
            qty: Some(o.qty.into()),
            filled_qty: Some(o.filled_qty.into()),
            created_at: Some(o.created_at.into()),
        }
    }
}

impl TryFrom<pb::Order> for Order {
    type Error = ConvertError;
    fn try_from(p: pb::Order) -> Result<Self, ConvertError> {
        let id: OrderId = req("id", p.id)?.into();
        let client_id: ClientOrderId = req("client_id", p.client_id)?.try_into()?;
        let symbol: Symbol = req("symbol", p.symbol)?.try_into()?;
        let side = pb::Side::try_from(p.side)
            .map_err(|_| ConvertError::InvalidEnum("side", p.side))
            .and_then(Side::try_from)?;
        let order_type = pb::OrderType::try_from(p.order_type)
            .map_err(|_| ConvertError::InvalidEnum("order_type", p.order_type))
            .and_then(OrderType::try_from)?;
        let tif = pb::TimeInForce::try_from(p.tif)
            .map_err(|_| ConvertError::InvalidEnum("tif", p.tif))
            .and_then(TimeInForce::try_from)?;
        let price: Price = req("price", p.price)?.try_into()?;
        let qty: Qty = req("qty", p.qty)?.try_into()?;
        let filled_qty: Qty = req("filled_qty", p.filled_qty)?.try_into()?;
        let created_at: Timestamp = req("created_at", p.created_at)?.into();

        // Order state is not represented on the wire; default to New and let
        // the engine recompute. If a partial fill has been recorded, surface
        // PartiallyFilled so callers can distinguish.
        let mut o = Order::new(
            id, client_id, symbol, side, order_type, tif, price, qty, created_at,
        );
        o.filled_qty = filled_qty;
        if filled_qty.is_positive() {
            o.state = OrderState::PartiallyFilled;
        }
        Ok(o)
    }
}

// ── Fill ─────────────────────────────────────────────────────────────────────

impl From<Fill> for pb::Fill {
    fn from(f: Fill) -> Self {
        pb::Fill {
            trade_id: f.trade_id,
            symbol: Some(f.symbol.into()),
            maker_order_id: Some(f.maker_order_id.into()),
            taker_order_id: Some(f.taker_order_id.into()),
            taker_side: pb::Side::from(f.taker_side) as i32,
            price: Some(f.price.into()),
            qty: Some(f.qty.into()),
            ts: Some(f.ts.into()),
        }
    }
}

// ── ExecutionReport ─────────────────────────────────────────────────────────

impl From<ExecutionReport> for pb::ExecutionReport {
    fn from(e: ExecutionReport) -> Self {
        pb::ExecutionReport {
            exec_type: pb::ExecType::from(e.exec_type) as i32,
            order_id: Some(e.order_id.into()),
            symbol: Some(e.symbol.into()),
            side: pb::Side::from(e.side) as i32,
            cumulative_filled: Some(e.cumulative_filled.into()),
            last_fill_qty: Some(e.last_fill_qty.into()),
            last_fill_price: Some(e.last_fill_price.into()),
            remaining: Some(e.remaining.into()),
            reject_reason: e
                .reject_reason
                .map_or(0, |r| pb::RejectReason::from(r) as i32),
            ts: Some(e.ts.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_roundtrip() {
        let p = Price::from_decimal("50000.12345678", Scale::new(8)).unwrap();
        let pp: pb::Price = p.into();
        let back: Price = pp.try_into().unwrap();
        assert_eq!(p, back);
    }

    #[test]
    fn qty_roundtrip() {
        let q = Qty::from_decimal("1.5", Scale::new(8)).unwrap();
        let pq: pb::Qty = q.into();
        let back: Qty = pq.try_into().unwrap();
        assert_eq!(q, back);
    }

    #[test]
    fn symbol_roundtrip() {
        let s = Symbol::new("BTC-USD").unwrap();
        let ps: pb::Symbol = s.into();
        let back: Symbol = ps.try_into().unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn side_roundtrip() {
        for s in [Side::Buy, Side::Sell] {
            let pb_side: pb::Side = s.into();
            let back: Side = pb_side.try_into().unwrap();
            assert_eq!(s, back);
        }
    }

    #[test]
    fn order_roundtrip() {
        let o = Order::new(
            OrderId::from_raw(42),
            ClientOrderId::new("c-42").unwrap(),
            Symbol::new("BTC-USD").unwrap(),
            Side::Buy,
            OrderType::Limit,
            TimeInForce::Gtc,
            Price::from_decimal("100.0", Scale::new(8)).unwrap(),
            Qty::from_decimal("5.0", Scale::new(8)).unwrap(),
            Timestamp::from_nanos(1_234_567_890),
        );
        let po: pb::Order = o.clone().into();
        let back: Order = po.try_into().unwrap();
        assert_eq!(o.id, back.id);
        assert_eq!(o.client_id, back.client_id);
        assert_eq!(o.symbol, back.symbol);
        assert_eq!(o.side, back.side);
        assert_eq!(o.qty, back.qty);
        assert_eq!(o.price, back.price);
    }

    #[test]
    fn fill_one_way() {
        let f = Fill {
            trade_id: 99,
            symbol: Symbol::new("BTC-USD").unwrap(),
            maker_order_id: OrderId::from_raw(1),
            taker_order_id: OrderId::from_raw(2),
            taker_side: Side::Buy,
            price: Price::from_decimal("100.0", Scale::new(8)).unwrap(),
            qty: Qty::from_decimal("5.0", Scale::new(8)).unwrap(),
            ts: Timestamp::from_nanos(123),
        };
        let pf: pb::Fill = f.into();
        assert_eq!(pf.trade_id, 99);
    }
}
