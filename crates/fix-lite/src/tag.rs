//! FIX 4.4 tag constants used on the trading hot path.
//! Full specification: <https://fiximate.fixtrading.org/>.

// ── Header (every message starts with these) ──
/// BeginString — fixed `"FIX.4.4"`.
pub const BEGIN_STRING: u32 = 8;
/// BodyLength — body byte count (excludes 8, 9, 10).
pub const BODY_LENGTH: u32 = 9;
/// MsgType — `D`/`F`/`G`/`8`/`A`/`5`/`0`/`3` ...
pub const MSG_TYPE: u32 = 35;
/// SenderCompID.
pub const SENDER_COMP_ID: u32 = 49;
/// TargetCompID.
pub const TARGET_COMP_ID: u32 = 56;
/// MsgSeqNum (strictly monotonic per session).
pub const MSG_SEQ_NUM: u32 = 34;
/// SendingTime (`yyyyMMdd-HH:mm:ss.SSS`).
pub const SENDING_TIME: u32 = 52;

// ── Trailer (always last) ──
/// CheckSum (3-digit decimal).
pub const CHECKSUM: u32 = 10;

// ── Logon / Logout ──
/// EncryptMethod (0 = None).
pub const ENCRYPT_METHOD: u32 = 98;
/// HeartBtInt — heartbeat interval (seconds).
pub const HEART_BT_INT: u32 = 108;
/// Text — free-form message text.
pub const TEXT: u32 = 58;

// ── NewOrderSingle / Cancel / Replace / ExecutionReport ──
/// ClOrdID — client order id (FIX idempotency anchor).
pub const CL_ORD_ID: u32 = 11;
/// OrigClOrdID — original ClOrdID (referenced by Cancel/Replace).
pub const ORIG_CL_ORD_ID: u32 = 41;
/// OrderID — server-assigned order id.
pub const ORDER_ID: u32 = 37;
/// Symbol.
pub const SYMBOL: u32 = 55;
/// Side (1 = Buy, 2 = Sell).
pub const SIDE: u32 = 54;
/// OrderQty.
pub const ORDER_QTY: u32 = 38;
/// OrdType (1 = Market, 2 = Limit, ...).
pub const ORD_TYPE: u32 = 40;
/// Price.
pub const PRICE: u32 = 44;
/// TimeInForce (0 = Day, 1 = GTC, 3 = IOC, 4 = FOK).
pub const TIME_IN_FORCE: u32 = 59;
/// ExecType (0 = New, 4 = Canceled, 5 = Replaced, F = Trade, 8 = Rejected).
pub const EXEC_TYPE: u32 = 150;
/// OrdStatus.
pub const ORD_STATUS: u32 = 39;
/// LeavesQty — remaining quantity.
pub const LEAVES_QTY: u32 = 151;
/// CumQty — cumulative filled quantity.
pub const CUM_QTY: u32 = 14;
/// LastQty — last fill quantity.
pub const LAST_QTY: u32 = 32;
/// LastPx — last fill price.
pub const LAST_PX: u32 = 31;
/// AvgPx — average fill price.
pub const AVG_PX: u32 = 6;

// ── Heartbeat / TestRequest / Resend ──
/// TestReqID.
pub const TEST_REQ_ID: u32 = 112;
/// BeginSeqNo.
pub const BEGIN_SEQ_NO: u32 = 7;
/// EndSeqNo.
pub const END_SEQ_NO: u32 = 16;

// MsgType literals.
// "0"=Heartbeat, "A"=Logon, "5"=Logout, "1"=TestRequest, "2"=ResendRequest,
// "3"=Reject, "D"=NewOrderSingle, "F"=OrderCancelRequest,
// "G"=OrderCancelReplaceRequest, "8"=ExecutionReport, "9"=OrderCancelReject.

/// Heartbeat.
pub const MSG_HEARTBEAT: &str = "0";
/// Logon.
pub const MSG_LOGON: &str = "A";
/// Logout.
pub const MSG_LOGOUT: &str = "5";
/// TestRequest.
pub const MSG_TEST_REQUEST: &str = "1";
/// ResendRequest.
pub const MSG_RESEND_REQUEST: &str = "2";
/// Session-level Reject.
pub const MSG_REJECT: &str = "3";
/// NewOrderSingle.
pub const MSG_NEW_ORDER_SINGLE: &str = "D";
/// OrderCancelRequest.
pub const MSG_ORDER_CANCEL_REQUEST: &str = "F";
/// OrderCancelReplaceRequest.
pub const MSG_ORDER_CANCEL_REPLACE: &str = "G";
/// ExecutionReport.
pub const MSG_EXECUTION_REPORT: &str = "8";
/// OrderCancelReject.
pub const MSG_ORDER_CANCEL_REJECT: &str = "9";
