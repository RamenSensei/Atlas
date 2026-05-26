#![warn(missing_docs)]
#![warn(rust_2018_idioms)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::doc_markdown)]
#![allow(clippy::too_many_lines)]

//! `fix-lite` — minimal FIX 4.4 TagValue codec and session state machine.
//!
//! FIX 4.4 is the de-facto electronic-trading protocol. The wire format
//! is `tag=value` fields separated by SOH (`0x01`). Key header fields
//! used here:
//!
//! - `8` BeginString (`"FIX.4.4"`)
//! - `9` BodyLength (excludes `8`, `9`, `10`)
//! - `35` MsgType (`D`=NewOrderSingle, `F`=Cancel, `G`=Replace,
//!   `8`=ExecutionReport, `A`=Logon, `5`=Logout, `0`=Heartbeat, ...)
//! - `49`/`56` SenderCompID / TargetCompID
//! - `34` MsgSeqNum (strictly monotonic per session)
//! - `52` SendingTime (`yyyyMMdd-HH:mm:ss.SSS`)
//! - `10` CheckSum (3-digit decimal, sum of preceding bytes mod 256)
//!
//! # Modules
//!
//! - [`tag`] — tag-number constants.
//! - [`wire`] — wire-format codec (SOH framing, checksum, body length).
//! - [`message`] — strongly-typed [`FixMessage`] (NewOrderSingle,
//!   ExecutionReport, ...).
//! - [`session`] — session state machine (Logon/Logout/Heartbeat/Resend).

/// Error type.
pub mod error;
/// Strongly-typed messages.
pub mod message;
/// Session state machine.
pub mod session;
/// FIX tag-number constants.
pub mod tag;
/// Wire-format codec.
pub mod wire;

pub use error::FixError;
pub use message::FixMessage;
pub use session::{FixSession, SessionState};
pub use wire::{decode_raw, encode_raw, RawMessage, SOH};
