//! End-to-end integration test: risk → match → book.
//!
//! Verifies:
//! 1. risk correctly blocks violating orders (MaxQty / KillSwitch)
//! 2. approved orders reach the matching engine
//! 3. `BookUpdate`s applied to `BTreeBook` keep best_bid/ask consistent
//! 4. `RiskContext.positions` accumulates correctly across fills
//! 5. quantity conservation across many orders

use book_core::{BTreeBook, OrderBook};
use core_types::{
    ClientOrderId, OrderId, OrderType, Price, Qty, Side, Symbol, TimeInForce, Timestamp,
};
use matching_engine::{MatchingEngine, Order};
use risk_engine::{
    rules::{KillSwitch, MaxOpenOrders, MaxOrderQty, MaxPosition},
    Decision, RiskContext, RiskEngine,
};

fn sym() -> Symbol {
    Symbol::new("BTC-USD").unwrap()
}

fn mk(id: u64, side: Side, price: i64, qty: i64) -> Order {
    Order::new(
        OrderId::from_raw(id),
        ClientOrderId::new(&format!("c{id}")).unwrap(),
        sym(),
        side,
        OrderType::Limit,
        TimeInForce::Gtc,
        Price::new(price),
        Qty::new(qty),
        Timestamp::from_nanos(id as i64),
    )
}

/// Full pipeline: risk → match → book.
struct Pipeline {
    risk: RiskEngine,
    ctx: RiskContext,
    engine: MatchingEngine,
    book: BTreeBook,
}

impl Pipeline {
    fn new() -> Self {
        let mut risk = RiskEngine::new();
        risk.register(Box::new(MaxOrderQty {
            max_qty: Qty::new(100),
        }))
        .unwrap();
        risk.register(Box::new(MaxPosition {
            max_abs_qty: Qty::new(1000),
        }))
        .unwrap();
        risk.register(Box::new(MaxOpenOrders { max: 1000 })).unwrap();
        risk.register(Box::new(KillSwitch)).unwrap();

        Self {
            risk,
            ctx: RiskContext::new(),
            engine: MatchingEngine::new(sym()),
            book: BTreeBook::new(),
        }
    }

    /// Submit an order; returns (decision, taker_filled_qty).
    fn submit(&mut self, order: Order) -> (Decision, i64) {
        let decision = self.risk.evaluate(&self.ctx, &order);
        if decision.is_rejected() {
            return (decision, 0);
        }
        let fx = self.engine.place_order(order.clone()).unwrap();

        let mut taker_filled = 0_i64;
        for f in &fx.fills {
            taker_filled += f.qty.raw();
            // Single-account simplification for this harness: makers are
            // treated as external LPs, so only the taker side updates this
            // account's position.
            self.ctx.apply_fill(f.symbol, f.taker_side, f.price, f.qty);
        }

        for u in fx.book_updates {
            self.book.apply_update(u).unwrap();
        }

        (decision, taker_filled)
    }
}

#[test]
fn safe_order_passes_pipeline_and_rests_on_book() {
    let mut p = Pipeline::new();

    let (d, filled) = p.submit(mk(1, Side::Buy, 100, 10));
    assert!(matches!(d, Decision::Approved { .. }));
    assert_eq!(filled, 0); // no ask, no fill
    assert_eq!(p.book.best_bid(), Some((Price::new(100), Qty::new(10))));
}

#[test]
fn risk_blocks_oversize_order_does_not_reach_book() {
    let mut p = Pipeline::new();

    let (d, _) = p.submit(mk(1, Side::Buy, 100, 200)); // > MaxOrderQty=100
    assert!(d.is_rejected());
    assert!(p.book.best_bid().is_none());
    assert_eq!(p.book.bid_level_count(), 0);
}

#[test]
fn cross_orders_match_and_book_reflects_state() {
    let mut p = Pipeline::new();
    p.submit(mk(1, Side::Sell, 110, 5));
    let (_, filled) = p.submit(mk(2, Side::Buy, 110, 5));
    assert_eq!(filled, 5);
    assert!(p.book.best_bid().is_none());
    assert!(p.book.best_ask().is_none());
}

#[test]
fn partial_fill_book_residual() {
    let mut p = Pipeline::new();
    p.submit(mk(1, Side::Sell, 110, 3));
    let (_, filled) = p.submit(mk(2, Side::Buy, 110, 5));
    assert_eq!(filled, 3);
    // residual 2 rests on the bid at 110
    assert_eq!(p.book.best_bid(), Some((Price::new(110), Qty::new(2))));
    assert!(p.book.best_ask().is_none());
}

#[test]
fn position_tracking_after_fills() {
    let mut p = Pipeline::new();
    p.submit(mk(1, Side::Sell, 100, 10));      // maker (external LP), not tracked
    p.submit(mk(2, Side::Buy, 100, 10));       // taker = this account, buy 10
    assert_eq!(p.ctx.position(&sym()).net_qty.raw(), 10);
    p.submit(mk(3, Side::Sell, 105, 10));      // maker
    p.submit(mk(4, Side::Buy, 105, 5));        // taker buy 5
    let pos = p.ctx.position(&sym());
    assert_eq!(pos.net_qty.raw(), 15);
    // weighted avg = (10*100 + 5*105)/15 = 1525/15 = 101 (integer div)
    assert_eq!(pos.avg_cost.raw(), 101);
}

#[test]
fn kill_switch_blocks_everything() {
    let mut p = Pipeline::new();
    p.ctx.kill_switch_on = true;

    let (d, _) = p.submit(mk(1, Side::Buy, 100, 5));
    assert!(d.is_rejected());
    assert!(p.book.best_bid().is_none());
}

#[test]
fn max_position_blocks_after_enough_buys() {
    let mut p = Pipeline::new();
    // Small MaxPosition to trip the limit quickly.
    let mut risk = RiskEngine::new();
    risk.register(Box::new(MaxOrderQty {
        max_qty: Qty::new(100),
    }))
    .unwrap();
    risk.register(Box::new(MaxPosition {
        max_abs_qty: Qty::new(20),
    }))
    .unwrap();
    p.risk = risk;

    // Stage an ask.
    p.submit(mk(100, Side::Sell, 100, 15));
    // Buy 15 → position long 15 (OK, < 20).
    let (d1, filled1) = p.submit(mk(1, Side::Buy, 100, 15));
    assert!(matches!(d1, Decision::Approved { .. }));
    assert_eq!(filled1, 15);

    // Buy 10 more → projected long 25, should be rejected.
    p.submit(mk(101, Side::Sell, 100, 10));
    let (d2, _filled2) = p.submit(mk(2, Side::Buy, 100, 10));
    assert!(d2.is_rejected());
}

#[test]
fn pipeline_qty_conservation_across_many_orders() {
    use rand::{Rng, SeedableRng};

    let mut p = Pipeline::new();
    let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(7);

    let mut total_taker_filled = 0_i64;
    let mut total_qty_placed = 0_i64;

    for i in 1..=200u64 {
        let side = if rng.gen_bool(0.5) {
            Side::Buy
        } else {
            Side::Sell
        };
        let px = rng.gen_range(95..=105);
        let qty = rng.gen_range(1..=20);
        let (d, filled) = p.submit(mk(i, side, px, qty));
        if !d.is_rejected() {
            total_taker_filled += filled;
            total_qty_placed += qty;
        }
    }

    // Invariant: total taker fills <= total placed.
    assert!(total_taker_filled * 2 <= total_qty_placed);
    // Invariant: book never crosses.
    if let (Some((bid, _)), Some((ask, _))) =
        (p.book.best_bid(), p.book.best_ask())
    {
        assert!(bid < ask, "crossed book: bid={bid:?} ask={ask:?}");
    }
}
