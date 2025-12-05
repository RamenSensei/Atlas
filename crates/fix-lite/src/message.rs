//! Strongly-typed FIX message wrappers built on top of [`RawMessage`].
//!
//! Each variant captures a logical message (NewOrderSingle,
//! ExecutionReport, ...) with type-safe fields (`Qty`, `Price`, `Symbol`)
//! instead of opaque strings. The `to_raw`/`from_raw` conversions handle
//! the tag-to-value mapping.

use core_types::{
    ClientOrderId, OrderId, OrderType, Price, Qty, RejectReason, Scale, Side, Symbol, TimeInForce,
};

use crate::error::FixError;
use crate::tag;
use crate::wire::{decode_raw, encode_raw, RawMessage};

/// Strongly-typed FIX messages supported by this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixMessage {
    /// Logon (`35=A`).
    Logon {
        /// SenderCompID.
        sender: String,
        /// TargetCompID.
        target: String,
        /// MsgSeqNum.
        seq: u64,
        /// Heartbeat interval (seconds).
        heart_bt_int: u32,
    },
    /// Logout (`35=5`).
    Logout {
        /// SenderCompID.
        sender: String,
        /// TargetCompID.
        target: String,
        /// MsgSeqNum.
        seq: u64,
        /// Optional reason text.
        text: Option<String>,
    },
    /// Heartbeat (`35=0`).
    Heartbeat {
        /// SenderCompID.
        sender: String,
        /// TargetCompID.
        target: String,
        /// MsgSeqNum.
        seq: u64,
        /// Optional TestReqID echo.
        test_req_id: Option<String>,
    },
    /// NewOrderSingle (`35=D`).
    NewOrderSingle {
        /// SenderCompID.
        sender: String,
        /// TargetCompID.
        target: String,
        /// MsgSeqNum.
        seq: u64,
        /// Client order id.
        cl_ord_id: ClientOrderId,
        /// Symbol.
        symbol: Symbol,
        /// Side.
        side: Side,
        /// Quantity.
        qty: Qty,
        /// Order type.
        ord_type: OrderType,
        /// Price (zero for Market).
        price: Price,
        /// Time-in-force.
        tif: TimeInForce,
    },
    /// OrderCancelRequest (`35=F`).
    OrderCancelRequest {
        /// SenderCompID.
        sender: String,
        /// TargetCompID.
        target: String,
        /// MsgSeqNum.
        seq: u64,
        /// Original ClOrdID being cancelled.
        orig_cl_ord_id: ClientOrderId,
        /// New ClOrdID for the cancel itself.
        cl_ord_id: ClientOrderId,
        /// Server-assigned order id (optional).
        order_id: Option<OrderId>,
        /// Symbol.
        symbol: Symbol,
        /// Side.
        side: Side,
    },
    /// ExecutionReport (`35=8`).
    ExecutionReport {
        /// SenderCompID.
        sender: String,
        /// TargetCompID.
        target: String,
        /// MsgSeqNum.
        seq: u64,
        /// Server order id.
        order_id: OrderId,
        /// Client order id.
        cl_ord_id: ClientOrderId,
        /// ExecType (`"0"`=New, `"4"`=Canceled, `"F"`=Trade, `"8"`=Rejected, ...).
        exec_type: String,
        /// Symbol.
        symbol: Symbol,
        /// Side.
        side: Side,
        /// Cumulative filled quantity.
        cum_qty: Qty,
        /// Remaining quantity.
        leaves_qty: Qty,
        /// Average fill price.
        avg_px: Price,
        /// Last fill quantity (Trade only).
        last_qty: Option<Qty>,
        /// Last fill price (Trade only).
        last_px: Option<Price>,
        /// Reject reason (Rejected only).
        reject_reason: Option<RejectReason>,
    },
}

impl FixMessage {
    /// Encode to wire bytes.
    pub fn encode(&self) -> Result<Vec<u8>, FixError> {
        let raw = self.to_raw()?;
        encode_raw(&raw)
    }

    /// Decode from wire bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, FixError> {
        let raw = decode_raw(bytes)?;
        Self::from_raw(&raw)
    }

    /// Convert to a [`RawMessage`] (tag/value map).
    pub fn to_raw(&self) -> Result<RawMessage, FixError> {
        let mut r = RawMessage::new();
        r.set(tag::BEGIN_STRING, "FIX.4.4");
        let now = sending_time_now();

        match self {
            Self::Logon {
                sender,
                target,
                seq,
                heart_bt_int,
            } => {
                r.set(tag::MSG_TYPE, tag::MSG_LOGON)
                    .set(tag::SENDER_COMP_ID, sender)
                    .set(tag::TARGET_COMP_ID, target)
                    .set(tag::MSG_SEQ_NUM, seq.to_string())
                    .set(tag::SENDING_TIME, now)
                    .set(tag::ENCRYPT_METHOD, "0")
                    .set(tag::HEART_BT_INT, heart_bt_int.to_string());
            }
            Self::Logout {
                sender,
                target,
                seq,
                text,
            } => {
                r.set(tag::MSG_TYPE, tag::MSG_LOGOUT)
                    .set(tag::SENDER_COMP_ID, sender)
                    .set(tag::TARGET_COMP_ID, target)
                    .set(tag::MSG_SEQ_NUM, seq.to_string())
                    .set(tag::SENDING_TIME, now);
                if let Some(t) = text {
                    r.set(tag::TEXT, t);
                }
            }
            Self::Heartbeat {
                sender,
                target,
                seq,
                test_req_id,
            } => {
                r.set(tag::MSG_TYPE, tag::MSG_HEARTBEAT)
                    .set(tag::SENDER_COMP_ID, sender)
                    .set(tag::TARGET_COMP_ID, target)
                    .set(tag::MSG_SEQ_NUM, seq.to_string())
                    .set(tag::SENDING_TIME, now);
                if let Some(t) = test_req_id {
                    r.set(tag::TEST_REQ_ID, t);
                }
            }
            Self::NewOrderSingle {
                sender,
                target,
                seq,
                cl_ord_id,
                symbol,
                side,
                qty,
                ord_type,
                price,
                tif,
            } => {
                r.set(tag::MSG_TYPE, tag::MSG_NEW_ORDER_SINGLE)
                    .set(tag::SENDER_COMP_ID, sender)
                    .set(tag::TARGET_COMP_ID, target)
                    .set(tag::MSG_SEQ_NUM, seq.to_string())
                    .set(tag::SENDING_TIME, now)
                    .set(tag::CL_ORD_ID, cl_ord_id.as_str())
                    .set(tag::SYMBOL, symbol.as_str())
                    .set(tag::SIDE, side_to_fix(*side))
                    .set(tag::ORDER_QTY, qty.format_with_scale(Scale::new(8)))
                    .set(tag::ORD_TYPE, order_type_to_fix(*ord_type))
                    .set(tag::PRICE, price.format_with_scale(Scale::new(8)))
                    .set(tag::TIME_IN_FORCE, tif_to_fix(*tif));
            }
            Self::OrderCancelRequest {
                sender,
                target,
                seq,
                orig_cl_ord_id,
                cl_ord_id,
                order_id,
                symbol,
                side,
            } => {
                r.set(tag::MSG_TYPE, tag::MSG_ORDER_CANCEL_REQUEST)
                    .set(tag::SENDER_COMP_ID, sender)
                    .set(tag::TARGET_COMP_ID, target)
                    .set(tag::MSG_SEQ_NUM, seq.to_string())
                    .set(tag::SENDING_TIME, now)
                    .set(tag::ORIG_CL_ORD_ID, orig_cl_ord_id.as_str())
                    .set(tag::CL_ORD_ID, cl_ord_id.as_str())
                    .set(tag::SYMBOL, symbol.as_str())
                    .set(tag::SIDE, side_to_fix(*side));
                if let Some(oid) = order_id {
                    r.set(tag::ORDER_ID, format!("{:x}", oid.raw()));
                }
            }
            Self::ExecutionReport {
                sender,
                target,
                seq,
                order_id,
                cl_ord_id,
                exec_type,
                symbol,
                side,
                cum_qty,
                leaves_qty,
                avg_px,
                last_qty,
                last_px,
                reject_reason: _,
            } => {
                r.set(tag::MSG_TYPE, tag::MSG_EXECUTION_REPORT)
                    .set(tag::SENDER_COMP_ID, sender)
                    .set(tag::TARGET_COMP_ID, target)
                    .set(tag::MSG_SEQ_NUM, seq.to_string())
                    .set(tag::SENDING_TIME, now)
                    .set(tag::ORDER_ID, format!("{:x}", order_id.raw()))
                    .set(tag::CL_ORD_ID, cl_ord_id.as_str())
                    .set(tag::EXEC_TYPE, exec_type)
                    .set(tag::ORD_STATUS, exec_type) // simplified
                    .set(tag::SYMBOL, symbol.as_str())
                    .set(tag::SIDE, side_to_fix(*side))
                    .set(tag::CUM_QTY, cum_qty.format_with_scale(Scale::new(8)))
                    .set(tag::LEAVES_QTY, leaves_qty.format_with_scale(Scale::new(8)))
                    .set(tag::AVG_PX, avg_px.format_with_scale(Scale::new(8)));
                if let Some(lq) = last_qty {
                    r.set(tag::LAST_QTY, lq.format_with_scale(Scale::new(8)));
                }
                if let Some(lp) = last_px {
                    r.set(tag::LAST_PX, lp.format_with_scale(Scale::new(8)));
                }
            }
        }
        Ok(r)
    }

    /// Build from a [`RawMessage`].
    pub fn from_raw(raw: &RawMessage) -> Result<Self, FixError> {
        let msg_type = raw.require(tag::MSG_TYPE)?;
        let sender = raw.require(tag::SENDER_COMP_ID)?.to_string();
        let target = raw.require(tag::TARGET_COMP_ID)?.to_string();
        let seq: u64 = raw.require(tag::MSG_SEQ_NUM)?.parse().map_err(|_| {
            FixError::InvalidValue {
                tag: tag::MSG_SEQ_NUM,
                value: "non-u64".into(),
            }
        })?;

        match msg_type {
            x if x == tag::MSG_LOGON => {
                let hb: u32 = raw.require(tag::HEART_BT_INT)?.parse().map_err(|_| {
                    FixError::InvalidValue {
                        tag: tag::HEART_BT_INT,
                        value: "non-u32".into(),
                    }
                })?;
                Ok(Self::Logon {
                    sender,
                    target,
                    seq,
                    heart_bt_int: hb,
                })
            }
            x if x == tag::MSG_LOGOUT => Ok(Self::Logout {
                sender,
                target,
                seq,
                text: raw.get(tag::TEXT).map(String::from),
            }),
            x if x == tag::MSG_HEARTBEAT => Ok(Self::Heartbeat {
                sender,
                target,
                seq,
                test_req_id: raw.get(tag::TEST_REQ_ID).map(String::from),
            }),
            x if x == tag::MSG_NEW_ORDER_SINGLE => {
                let cl_ord_id = ClientOrderId::new(raw.require(tag::CL_ORD_ID)?)
                    .map_err(|e| FixError::InvalidValue {
                        tag: tag::CL_ORD_ID,
                        value: e.to_string(),
                    })?;
                let symbol = Symbol::new(raw.require(tag::SYMBOL)?).map_err(|e| {
                    FixError::InvalidValue {
                        tag: tag::SYMBOL,
                        value: e.to_string(),
                    }
                })?;
                let side = fix_to_side(raw.require(tag::SIDE)?)?;
                let qty = Qty::from_decimal(raw.require(tag::ORDER_QTY)?, Scale::new(8))
                    .map_err(|e| FixError::InvalidValue {
                        tag: tag::ORDER_QTY,
                        value: e.to_string(),
                    })?;
                let ord_type = fix_to_order_type(raw.require(tag::ORD_TYPE)?)?;
                let price = Price::from_decimal(
                    raw.get(tag::PRICE).unwrap_or("0"),
                    Scale::new(8),
                )
                .map_err(|e| FixError::InvalidValue {
                    tag: tag::PRICE,
                    value: e.to_string(),
                })?;
                let tif = fix_to_tif(raw.get(tag::TIME_IN_FORCE).unwrap_or("1"))?;
                Ok(Self::NewOrderSingle {
                    sender,
                    target,
                    seq,
                    cl_ord_id,
                    symbol,
                    side,
                    qty,
                    ord_type,
                    price,
                    tif,
                })
            }
            other => Err(FixError::Malformed(format!(
                "unsupported MsgType: {other}"
            ))),
        }
    }
}

fn side_to_fix(s: Side) -> &'static str {
    match s {
        Side::Buy => "1",
        Side::Sell => "2",
    }
}

fn fix_to_side(s: &str) -> Result<Side, FixError> {
    match s {
        "1" => Ok(Side::Buy),
        "2" => Ok(Side::Sell),
        _ => Err(FixError::InvalidValue {
            tag: tag::SIDE,
            value: s.into(),
        }),
    }
}

fn order_type_to_fix(o: OrderType) -> &'static str {
    match o {
        OrderType::Market => "1",
        OrderType::Limit => "2",
        OrderType::StopMarket => "3",
        OrderType::StopLimit => "4",
        // IOC/FOK/PostOnly are limit variants distinguished by ExecInst/TIF.
        OrderType::Ioc | OrderType::Fok | OrderType::PostOnly => "2",
    }
}

fn fix_to_order_type(s: &str) -> Result<OrderType, FixError> {
    match s {
        "1" => Ok(OrderType::Market),
        "2" => Ok(OrderType::Limit),
        "3" => Ok(OrderType::StopMarket),
        "4" => Ok(OrderType::StopLimit),
        _ => Err(FixError::InvalidValue {
            tag: tag::ORD_TYPE,
            value: s.into(),
        }),
    }
}

fn tif_to_fix(t: TimeInForce) -> &'static str {
    match t {
        TimeInForce::Day => "0",
        TimeInForce::Gtc => "1",
        TimeInForce::Opg => "2",
        TimeInForce::Ioc => "3",
        TimeInForce::Fok => "4",
        TimeInForce::Gtd => "6",
    }
}

fn fix_to_tif(s: &str) -> Result<TimeInForce, FixError> {
    match s {
        "0" => Ok(TimeInForce::Day),
        "1" => Ok(TimeInForce::Gtc),
        "2" => Ok(TimeInForce::Opg),
        "3" => Ok(TimeInForce::Ioc),
        "4" => Ok(TimeInForce::Fok),
        "6" => Ok(TimeInForce::Gtd),
        _ => Err(FixError::InvalidValue {
            tag: tag::TIME_IN_FORCE,
            value: s.into(),
        }),
    }
}

/// Format the current UTC time as FIX SendingTime (`yyyyMMdd-HH:mm:ss.SSS`).
fn sending_time_now() -> String {
    let now = chrono::Utc::now();
    now.format("%Y%m%d-%H:%M:%S%.3f").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nos() -> FixMessage {
        FixMessage::NewOrderSingle {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 42,
            cl_ord_id: ClientOrderId::new("abc-123").unwrap(),
            symbol: Symbol::new("BTC-USD").unwrap(),
            side: Side::Buy,
            qty: Qty::from_decimal("1.5", Scale::new(8)).unwrap(),
            ord_type: OrderType::Limit,
            price: Price::from_decimal("50000.12", Scale::new(8)).unwrap(),
            tif: TimeInForce::Gtc,
        }
    }

    #[test]
    fn new_order_roundtrip() {
        let m = nos();
        let bytes = m.encode().unwrap();
        let back = FixMessage::decode(&bytes).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn logon_roundtrip() {
        let m = FixMessage::Logon {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 1,
            heart_bt_int: 30,
        };
        let bytes = m.encode().unwrap();
        let back = FixMessage::decode(&bytes).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn heartbeat_with_test_req_id() {
        let m = FixMessage::Heartbeat {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 5,
            test_req_id: Some("ping-1".into()),
        };
        let bytes = m.encode().unwrap();
        let back = FixMessage::decode(&bytes).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn logout_with_text() {
        let m = FixMessage::Logout {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 99,
            text: Some("end of day".into()),
        };
        let bytes = m.encode().unwrap();
        let back = FixMessage::decode(&bytes).unwrap();
        assert_eq!(m, back);
    }

    #[test]
    fn bytes_look_like_fix_protocol() {
        // Replace SOH with '|' for human inspection.
        let m = nos();
        let bytes = m.encode().unwrap();
        let pretty: String = bytes
            .iter()
            .map(|b| if *b == 0x01 { '|' } else { *b as char })
            .collect();
        assert!(pretty.starts_with("8=FIX.4.4|9="));
        assert!(pretty.contains("|35=D|"));
        assert!(pretty.contains("|11=abc-123|"));
        assert!(pretty.contains("|55=BTC-USD|"));
        assert!(pretty.ends_with("|"));
        // Trailing 10= field.
        assert!(pretty.contains("|10="));
    }
}
