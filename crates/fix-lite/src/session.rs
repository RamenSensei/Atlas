//! FIX session state machine.
//!
//! Implements a simplified Logon/Logout/Heartbeat/Resend flow:
//!
//! - State transitions: `Disconnected` → `LogonSent` → `Active` →
//!   `LogoutSent` → `Closed`.
//! - Inbound `MsgSeqNum` must be strictly monotonic; gaps trigger a
//!   `ResendRequest`.
//! - Heartbeats are emitted every `HeartBtInt` seconds; the peer is
//!   considered stale after 2× that interval.

use std::time::{Duration, Instant};

use crate::error::FixError;
use crate::message::FixMessage;

/// FIX session state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// Not connected.
    Disconnected,
    /// Logon sent, awaiting reply.
    LogonSent,
    /// Active: business messages allowed.
    Active,
    /// Logout sent, awaiting reply.
    LogoutSent,
    /// Closed.
    Closed,
}

/// Per-connection FIX session context.
///
/// The struct is unidirectional: `sender` is "me", `target` is "the other
/// side". Client and server each hold their own `FixSession`.
pub struct FixSession {
    /// Our CompID.
    pub sender: String,
    /// Peer CompID.
    pub target: String,
    /// Heartbeat interval (seconds).
    pub heart_bt_int: u32,

    out_seq: u64,
    in_seq: u64,
    state: SessionState,

    last_sent: Option<Instant>,
    last_recv: Option<Instant>,
}

impl FixSession {
    /// Build a fresh session in `Disconnected` state.
    #[must_use]
    pub fn new(sender: impl Into<String>, target: impl Into<String>, heart_bt_int: u32) -> Self {
        Self {
            sender: sender.into(),
            target: target.into(),
            heart_bt_int,
            out_seq: 1,
            in_seq: 1,
            state: SessionState::Disconnected,
            last_sent: None,
            last_recv: None,
        }
    }

    /// Current state.
    #[must_use]
    pub fn state(&self) -> SessionState {
        self.state
    }

    /// Next outbound seq to be sent.
    #[must_use]
    pub fn next_out_seq(&self) -> u64 {
        self.out_seq
    }

    /// Produce a Logon message.
    pub fn send_logon(&mut self) -> Result<FixMessage, FixError> {
        if self.state != SessionState::Disconnected {
            return Err(FixError::Session(format!(
                "cannot send Logon in state {:?}",
                self.state
            )));
        }
        let m = FixMessage::Logon {
            sender: self.sender.clone(),
            target: self.target.clone(),
            seq: self.out_seq,
            heart_bt_int: self.heart_bt_int,
        };
        self.out_seq += 1;
        self.state = SessionState::LogonSent;
        self.last_sent = Some(Instant::now());
        Ok(m)
    }

    /// Produce a Heartbeat.
    pub fn send_heartbeat(&mut self, test_req_id: Option<String>) -> Result<FixMessage, FixError> {
        if self.state != SessionState::Active {
            return Err(FixError::Session(format!(
                "cannot send Heartbeat in state {:?}",
                self.state
            )));
        }
        let m = FixMessage::Heartbeat {
            sender: self.sender.clone(),
            target: self.target.clone(),
            seq: self.out_seq,
            test_req_id,
        };
        self.out_seq += 1;
        self.last_sent = Some(Instant::now());
        Ok(m)
    }

    /// Produce a Logout.
    pub fn send_logout(&mut self, text: Option<String>) -> Result<FixMessage, FixError> {
        if self.state != SessionState::Active {
            return Err(FixError::Session(format!(
                "cannot send Logout in state {:?}",
                self.state
            )));
        }
        let m = FixMessage::Logout {
            sender: self.sender.clone(),
            target: self.target.clone(),
            seq: self.out_seq,
            text,
        };
        self.out_seq += 1;
        self.state = SessionState::LogoutSent;
        self.last_sent = Some(Instant::now());
        Ok(m)
    }

    /// Record that a business message was just sent (advance seq + last_sent).
    pub fn record_sent_business(&mut self) {
        self.out_seq += 1;
        self.last_sent = Some(Instant::now());
    }

    /// Handle an inbound message and return the action the caller should take.
    ///
    /// Returns one of:
    /// - `None` — no further action required.
    /// - `Send(msg)` — emit `msg` immediately.
    /// - `ResendRequest { begin, end }` — gap detected; request resend.
    pub fn on_inbound(&mut self, msg: &FixMessage) -> Result<SessionAction, FixError> {
        let seq = inbound_seq(msg);
        self.last_recv = Some(Instant::now());

        // Sequence-gap detection.
        if seq > self.in_seq {
            return Ok(SessionAction::ResendRequest {
                begin: self.in_seq,
                end: seq - 1,
            });
        }
        if seq < self.in_seq {
            // Duplicate or out-of-order: spec calls for PossDup handling; we ignore.
            return Ok(SessionAction::None);
        }
        self.in_seq += 1;

        match msg {
            FixMessage::Logon { .. } => match self.state {
                SessionState::Disconnected => {
                    // Server side: peer initiated Logon; reply with our Logon.
                    let reply = FixMessage::Logon {
                        sender: self.sender.clone(),
                        target: self.target.clone(),
                        seq: self.out_seq,
                        heart_bt_int: self.heart_bt_int,
                    };
                    self.out_seq += 1;
                    self.state = SessionState::Active;
                    self.last_sent = Some(Instant::now());
                    Ok(SessionAction::Send(Box::new(reply)))
                }
                SessionState::LogonSent => {
                    // Client side: peer's Logon response → Active.
                    self.state = SessionState::Active;
                    Ok(SessionAction::None)
                }
                _ => Err(FixError::Session(format!(
                    "unexpected Logon in state {:?}",
                    self.state
                ))),
            },
            FixMessage::Logout { .. } => match self.state {
                SessionState::Active => {
                    // Peer initiated Logout; reply and close.
                    let reply = FixMessage::Logout {
                        sender: self.sender.clone(),
                        target: self.target.clone(),
                        seq: self.out_seq,
                        text: None,
                    };
                    self.out_seq += 1;
                    self.state = SessionState::Closed;
                    Ok(SessionAction::Send(Box::new(reply)))
                }
                SessionState::LogoutSent => {
                    self.state = SessionState::Closed;
                    Ok(SessionAction::None)
                }
                _ => Err(FixError::Session(format!(
                    "unexpected Logout in state {:?}",
                    self.state
                ))),
            },
            // Heartbeats and business messages do not require a session-level response.
            FixMessage::Heartbeat { .. }
            | FixMessage::NewOrderSingle { .. }
            | FixMessage::OrderCancelRequest { .. }
            | FixMessage::ExecutionReport { .. } => Ok(SessionAction::None),
        }
    }

    /// Emit a heartbeat if no message has been sent for `heart_bt_int` seconds.
    #[must_use]
    pub fn poll_heartbeat(&mut self) -> Option<SessionAction> {
        if self.state != SessionState::Active {
            return None;
        }
        let due = Duration::from_secs(u64::from(self.heart_bt_int));
        if self.last_sent.map_or(true, |t| t.elapsed() >= due) {
            let m = FixMessage::Heartbeat {
                sender: self.sender.clone(),
                target: self.target.clone(),
                seq: self.out_seq,
                test_req_id: None,
            };
            self.out_seq += 1;
            self.last_sent = Some(Instant::now());
            return Some(SessionAction::Send(Box::new(m)));
        }
        None
    }

    /// Whether the peer is considered stale (silent for >2× heart_bt_int).
    #[must_use]
    pub fn is_peer_stale(&self) -> bool {
        let limit = Duration::from_secs(u64::from(self.heart_bt_int) * 2);
        match self.last_recv {
            Some(t) if t.elapsed() > limit => true,
            None if self.state == SessionState::Active => true,
            _ => false,
        }
    }
}

/// Caller-facing instruction returned by [`FixSession::on_inbound`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionAction {
    /// No follow-up action.
    None,
    /// Send this message immediately.
    Send(Box<FixMessage>),
    /// Issue a `ResendRequest` for `begin..=end`.
    ResendRequest {
        /// Inclusive lower bound.
        begin: u64,
        /// Inclusive upper bound.
        end: u64,
    },
}

fn inbound_seq(m: &FixMessage) -> u64 {
    match m {
        FixMessage::Logon { seq, .. }
        | FixMessage::Logout { seq, .. }
        | FixMessage::Heartbeat { seq, .. }
        | FixMessage::NewOrderSingle { seq, .. }
        | FixMessage::OrderCancelRequest { seq, .. }
        | FixMessage::ExecutionReport { seq, .. } => *seq,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logon_state_machine_client_side() {
        let mut s = FixSession::new("CLIENT", "ATLAS", 30);
        assert_eq!(s.state(), SessionState::Disconnected);

        let logon = s.send_logon().unwrap();
        assert!(matches!(logon, FixMessage::Logon { .. }));
        assert_eq!(s.state(), SessionState::LogonSent);

        // Simulate peer's Logon response.
        let resp = FixMessage::Logon {
            sender: "ATLAS".into(),
            target: "CLIENT".into(),
            seq: 1,
            heart_bt_int: 30,
        };
        let action = s.on_inbound(&resp).unwrap();
        assert_eq!(action, SessionAction::None);
        assert_eq!(s.state(), SessionState::Active);
    }

    #[test]
    fn logon_state_machine_server_side() {
        let mut s = FixSession::new("ATLAS", "CLIENT", 30);
        // Server side: peer Logon → reply Logon + Active.
        let inbound = FixMessage::Logon {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 1,
            heart_bt_int: 30,
        };
        let action = s.on_inbound(&inbound).unwrap();
        match action {
            SessionAction::Send(message) if matches!(*message, FixMessage::Logon { .. }) => {}
            other => panic!("expected Logon, got {other:?}"),
        }
        assert_eq!(s.state(), SessionState::Active);
    }

    #[test]
    fn seq_gap_triggers_resend() {
        let mut s = FixSession::new("CLIENT", "ATLAS", 30);
        s.send_logon().unwrap();
        // Peer first replies Logon (seq=1).
        s.on_inbound(&FixMessage::Logon {
            sender: "ATLAS".into(),
            target: "CLIENT".into(),
            seq: 1,
            heart_bt_int: 30,
        })
        .unwrap();

        // Then jumps to seq=5 (missing 2, 3, 4).
        let hb = FixMessage::Heartbeat {
            sender: "ATLAS".into(),
            target: "CLIENT".into(),
            seq: 5,
            test_req_id: None,
        };
        let action = s.on_inbound(&hb).unwrap();
        assert_eq!(action, SessionAction::ResendRequest { begin: 2, end: 4 });
    }

    #[test]
    fn logout_closes() {
        let mut s = FixSession::new("ATLAS", "CLIENT", 30);
        s.on_inbound(&FixMessage::Logon {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 1,
            heart_bt_int: 30,
        })
        .unwrap();
        assert_eq!(s.state(), SessionState::Active);

        let logout_in = FixMessage::Logout {
            sender: "CLIENT".into(),
            target: "ATLAS".into(),
            seq: 2,
            text: None,
        };
        let action = s.on_inbound(&logout_in).unwrap();
        match action {
            SessionAction::Send(message) if matches!(*message, FixMessage::Logout { .. }) => {}
            other => panic!("expected Logout reply, got {other:?}"),
        }
        assert_eq!(s.state(), SessionState::Closed);
    }

    #[test]
    fn cannot_logon_twice() {
        let mut s = FixSession::new("CLIENT", "ATLAS", 30);
        s.send_logon().unwrap();
        assert!(s.send_logon().is_err());
    }
}
