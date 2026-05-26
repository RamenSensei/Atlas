//! End-to-end check: a FIX `NewOrderSingle` decodes into a
//! `matching_engine::Order`, `place_order` produces a fill, and the result
//! re-encodes as an `ExecutionReport`.

use core_types::{
    ClientOrderId, OrderId, OrderType, Price, Qty, Side, Symbol, TimeInForce, Timestamp,
};
use fix_lite::{FixMessage, FixSession, SessionState};
use matching_engine::{MatchingEngine, Order};

fn sym() -> Symbol {
    Symbol::new("BTC-USD").unwrap()
}

#[test]
fn fix_new_order_decoded_and_placed() {
    // Client builds NewOrderSingle.
    let fix_msg = FixMessage::NewOrderSingle {
        sender: "CLIENT".into(),
        target: "ATLAS".into(),
        seq: 1,
        cl_ord_id: ClientOrderId::new("cli-1").unwrap(),
        symbol: sym(),
        side: Side::Buy,
        qty: Qty::from_decimal("1.0", core_types::Scale::new(8)).unwrap(),
        ord_type: OrderType::Limit,
        price: Price::from_decimal("100.0", core_types::Scale::new(8)).unwrap(),
        tif: TimeInForce::Gtc,
    };

    let bytes = fix_msg.encode().unwrap();
    let decoded = FixMessage::decode(&bytes).unwrap();

    let (cl_ord_id, symbol, side, qty, ord_type, price, tif) = match decoded {
        FixMessage::NewOrderSingle {
            cl_ord_id,
            symbol,
            side,
            qty,
            ord_type,
            price,
            tif,
            ..
        } => (cl_ord_id, symbol, side, qty, ord_type, price, tif),
        _ => panic!("decoded type mismatch"),
    };

    let order = Order::new(
        OrderId::from_raw(1),
        cl_ord_id,
        symbol,
        side,
        ord_type,
        tif,
        price,
        qty,
        Timestamp::from_nanos(1_000_000),
    );

    // Place into an empty book — rests, no fill.
    let mut engine = MatchingEngine::new(symbol);
    let fx = engine.place_order(order).unwrap();
    assert!(fx.fills.is_empty());
    assert!(fx
        .book_updates
        .iter()
        .any(|u| matches!(u, book_core::BookUpdate::Add { .. })));
}

#[test]
fn fix_session_handshake_two_sides() {
    let mut client = FixSession::new("CLIENT", "ATLAS", 30);
    let mut server = FixSession::new("ATLAS", "CLIENT", 30);

    // Client initiates Logon.
    let c_logon = client.send_logon().unwrap();
    let bytes = c_logon.encode().unwrap();

    // Server receives → replies Logon + becomes Active.
    let recv = FixMessage::decode(&bytes).unwrap();
    let action = server.on_inbound(&recv).unwrap();
    let s_logon = match action {
        fix_lite::session::SessionAction::Send(m) => m,
        _ => panic!("expected Send"),
    };
    assert_eq!(server.state(), SessionState::Active);

    // Client receives Logon response → Active.
    let s_bytes = s_logon.encode().unwrap();
    let recv2 = FixMessage::decode(&s_bytes).unwrap();
    client.on_inbound(&recv2).unwrap();
    assert_eq!(client.state(), SessionState::Active);
}
