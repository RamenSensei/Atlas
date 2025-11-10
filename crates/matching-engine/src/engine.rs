//! Price-Time Priority matching engine.
//!
//! Per-symbol price-level queues backed by `BTreeMap<Price, VecDeque<OrderId>>`
//! and a flat `HashMap<OrderId, Order>` for order lookup. `place_order`
//! produces a [`MatchEffects`] bundle of fills, execution reports, and book
//! updates.

use std::collections::{BTreeMap, HashMap, VecDeque};

use tracing::{debug, trace};

use book_core::BookUpdate;
use core_types::{
    ExecType, OrderId, OrderType, Price, Qty, RejectReason, Side, Symbol, TimeInForce, Timestamp,
};

use crate::error::MatchingError;
use crate::event::{ExecutionReport, Fill};
use crate::order::{Order, OrderState};

/// Outputs of a single matching invocation.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MatchEffects {
    /// Fills produced, in time order.
    pub fills: Vec<Fill>,
    /// Execution reports produced.
    pub reports: Vec<ExecutionReport>,
    /// Book updates to forward to subscribers.
    pub book_updates: Vec<BookUpdate>,
}

impl MatchEffects {
    fn push_fill(&mut self, f: Fill) {
        self.fills.push(f);
    }
    fn push_report(&mut self, r: ExecutionReport) {
        self.reports.push(r);
    }
    fn push_book(&mut self, u: BookUpdate) {
        self.book_updates.push(u);
    }
}

/// Price-Time Priority single-symbol matching engine.
pub struct MatchingEngine {
    /// Symbol handled by this engine instance.
    symbol: Symbol,
    /// Bid price levels (key ascending, top of book at `last_key_value`).
    bid_levels: BTreeMap<Price, VecDeque<OrderId>>,
    /// Ask price levels (key ascending, top of book at `first_key_value`).
    ask_levels: BTreeMap<Price, VecDeque<OrderId>>,
    /// All known orders (resting or terminal recent history).
    orders: HashMap<OrderId, Order>,
    /// Monotonic trade id counter.
    next_trade_id: u64,
    /// Idempotency map from `ClientOrderId` to server `OrderId`.
    client_ids: HashMap<core_types::ClientOrderId, OrderId>,
}

impl MatchingEngine {
    /// Constructs a new engine bound to `symbol`.
    #[must_use]
    pub fn new(symbol: Symbol) -> Self {
        Self {
            symbol,
            bid_levels: BTreeMap::new(),
            ask_levels: BTreeMap::new(),
            orders: HashMap::new(),
            next_trade_id: 0,
            client_ids: HashMap::new(),
        }
    }

    /// Best bid price and the number of resting orders at that price.
    #[must_use]
    pub fn best_bid(&self) -> Option<(Price, usize)> {
        self.bid_levels
            .last_key_value()
            .map(|(p, q)| (*p, q.len()))
    }

    /// Best ask price and the number of resting orders at that price.
    #[must_use]
    pub fn best_ask(&self) -> Option<(Price, usize)> {
        self.ask_levels
            .first_key_value()
            .map(|(p, q)| (*p, q.len()))
    }

    /// Looks up an order by id.
    #[must_use]
    pub fn get_order(&self, id: OrderId) -> Option<&Order> {
        self.orders.get(&id)
    }

    /// Submits a new order for matching.
    ///
    /// Performs basic validation, type-specific pre-checks (PostOnly, FOK),
    /// matches against the opposing side, and either rests the remainder or
    /// cancels it depending on the order type and TIF.
    pub fn place_order(&mut self, mut order: Order) -> Result<MatchEffects, MatchingError> {
        let mut fx = MatchEffects::default();

        // Basic validation.
        if order.symbol != self.symbol {
            return Err(MatchingError::Internal("symbol mismatch"));
        }
        if !order.qty.is_positive() {
            fx.push_report(ExecutionReport::rejected(
                order.id,
                order.symbol,
                order.side,
                RejectReason::QtyTooSmall,
                order.created_at,
            ));
            return Ok(fx);
        }
        if self.client_ids.contains_key(&order.client_id) {
            fx.push_report(ExecutionReport::rejected(
                order.id,
                order.symbol,
                order.side,
                RejectReason::DuplicateClientOrderId,
                order.created_at,
            ));
            return Ok(fx);
        }
        self.client_ids.insert(order.client_id, order.id);

        // PostOnly pre-check.
        if matches!(order.order_type, OrderType::PostOnly)
            && self.would_cross(order.side, order.price)
        {
            fx.push_report(ExecutionReport::rejected(
                order.id,
                order.symbol,
                order.side,
                RejectReason::PostOnlyWouldCross,
                order.created_at,
            ));
            return Ok(fx);
        }

        // FOK pre-check.
        if matches!(order.tif, TimeInForce::Fok)
            || matches!(order.order_type, OrderType::Fok)
        {
            if !self.can_fully_fill(order.side, order.price, order.qty, order.order_type) {
                fx.push_report(ExecutionReport::rejected(
                    order.id,
                    order.symbol,
                    order.side,
                    // FIX uses a dedicated reason; we reuse QtyTooLarge.
                    RejectReason::QtyTooLarge,
                    order.created_at,
                ));
                return Ok(fx);
            }
        }

        // Accepted.
        fx.push_report(ExecutionReport::accepted(
            order.id,
            order.symbol,
            order.side,
            order.qty,
            order.created_at,
        ));

        // Match against the opposing book.
        self.match_against_book(&mut order, &mut fx);

        // Handle any remainder.
        let remaining = order.remaining();
        if remaining.is_positive() {
            let should_rest = match (order.order_type, order.tif) {
                (OrderType::Limit | OrderType::PostOnly, TimeInForce::Gtc | TimeInForce::Day)
                | (OrderType::StopLimit, _) => true,
                (OrderType::Market | OrderType::Ioc | OrderType::Fok, _) => false,
                (_, TimeInForce::Ioc | TimeInForce::Fok) => false,
                _ => true,
            };

            if should_rest {
                order.state = if order.filled_qty.is_positive() {
                    OrderState::PartiallyFilled
                } else {
                    OrderState::New
                };
                self.rest_order(order.clone(), &mut fx);
            } else {
                order.state = if order.filled_qty.is_positive() {
                    OrderState::PartiallyFilled
                } else {
                    OrderState::Canceled
                };
                fx.push_report(ExecutionReport::canceled(
                    order.id,
                    order.symbol,
                    order.side,
                    remaining,
                    order.created_at,
                ));
            }
        }

        if order.is_fully_filled() {
            order.state = OrderState::Filled;
        }
        self.orders.insert(order.id, order);

        Ok(fx)
    }

    /// Cancels a resting order.
    pub fn cancel(
        &mut self,
        order_id: OrderId,
        ts: Timestamp,
    ) -> Result<MatchEffects, MatchingError> {
        let mut fx = MatchEffects::default();

        let order = self
            .orders
            .get_mut(&order_id)
            .ok_or(MatchingError::OrderNotFound(order_id))?;

        if order.state.is_terminal() {
            return Err(MatchingError::OrderNotFound(order_id));
        }

        let levels = match order.side {
            Side::Buy => &mut self.bid_levels,
            Side::Sell => &mut self.ask_levels,
        };

        let mut empty_level = false;
        if let Some(queue) = levels.get_mut(&order.price) {
            queue.retain(|id| *id != order_id);
            empty_level = queue.is_empty();
        }
        if empty_level {
            levels.remove(&order.price);
            fx.push_book(BookUpdate::Delete {
                side: order.side,
                price: order.price,
            });
        } else {
            fx.push_book(BookUpdate::Reduce {
                side: order.side,
                price: order.price,
                qty: order.remaining(),
            });
        }

        order.state = OrderState::Canceled;
        fx.push_report(ExecutionReport::canceled(
            order_id,
            order.symbol,
            order.side,
            order.remaining(),
            ts,
        ));

        Ok(fx)
    }

    /// Returns true if a resting order at `price` on `side` would cross the
    /// opposing top of book.
    fn would_cross(&self, side: Side, price: Price) -> bool {
        match side {
            Side::Buy => self
                .ask_levels
                .first_key_value()
                .map_or(false, |(ask, _)| price >= *ask),
            Side::Sell => self
                .bid_levels
                .last_key_value()
                .map_or(false, |(bid, _)| price <= *bid),
        }
    }

    /// Returns true if the opposing book can fully fill `need` at `price`.
    /// Used for FOK pre-checks.
    fn can_fully_fill(
        &self,
        side: Side,
        price: Price,
        need: Qty,
        order_type: OrderType,
    ) -> bool {
        let mut remaining = need.raw();
        let is_market = matches!(order_type, OrderType::Market);

        let opp = match side {
            Side::Buy => &self.ask_levels,
            Side::Sell => &self.bid_levels,
        };

        let iter: Box<dyn Iterator<Item = (&Price, &VecDeque<OrderId>)>> = match side {
            Side::Buy => Box::new(opp.iter()),
            Side::Sell => Box::new(opp.iter().rev()),
        };

        for (level_price, queue) in iter {
            if !is_market {
                let crosses = match side {
                    Side::Buy => price >= *level_price,
                    Side::Sell => price <= *level_price,
                };
                if !crosses {
                    break;
                }
            }
            for oid in queue {
                if let Some(o) = self.orders.get(oid) {
                    remaining -= o.remaining().raw();
                    if remaining <= 0 {
                        return true;
                    }
                }
            }
        }
        remaining <= 0
    }

    /// Core matching loop: consume the taker against successive levels of
    /// the opposing book.
    fn match_against_book(&mut self, taker: &mut Order, fx: &mut MatchEffects) {
        let is_market = matches!(taker.order_type, OrderType::Market);

        loop {
            if taker.remaining().is_zero() {
                break;
            }

            let opp_price = match taker.side {
                Side::Buy => self.ask_levels.keys().next().copied(),
                Side::Sell => self.bid_levels.keys().next_back().copied(),
            };

            let Some(opp_price) = opp_price else {
                break; // Opposing book is empty.
            };

            if !is_market {
                let crosses = match taker.side {
                    Side::Buy => taker.price >= opp_price,
                    Side::Sell => taker.price <= opp_price,
                };
                if !crosses {
                    break;
                }
            }

            let level_queue = match taker.side {
                Side::Buy => self.ask_levels.get_mut(&opp_price),
                Side::Sell => self.bid_levels.get_mut(&opp_price),
            };
            let Some(queue) = level_queue else {
                break;
            };

            let Some(maker_id) = queue.front().copied() else {
                // Empty level; remove it and try again.
                match taker.side {
                    Side::Buy => {
                        self.ask_levels.remove(&opp_price);
                    }
                    Side::Sell => {
                        self.bid_levels.remove(&opp_price);
                    }
                };
                continue;
            };

            // Take the maker out so we have an owned mutable copy.
            let mut maker = match self.orders.remove(&maker_id) {
                Some(o) => o,
                None => {
                    // Stale id; drop and continue.
                    queue.pop_front();
                    continue;
                }
            };

            // Self-trade prevention is left as an exercise; this engine has no
            // explicit account id.

            let fill_qty = Qty::new(taker.remaining().raw().min(maker.remaining().raw()));
            let fill_price = maker.price;
            let ts = taker.created_at;

            maker.filled_qty += fill_qty;
            taker.filled_qty += fill_qty;

            self.next_trade_id += 1;
            let fill = Fill {
                trade_id: self.next_trade_id,
                symbol: self.symbol,
                maker_order_id: maker.id,
                taker_order_id: taker.id,
                taker_side: taker.side,
                price: fill_price,
                qty: fill_qty,
                ts,
            };
            fx.push_fill(fill);

            fx.push_book(BookUpdate::Reduce {
                side: maker.side,
                price: maker.price,
                qty: fill_qty,
            });

            let taker_complete = taker.remaining().is_zero();
            fx.push_report(ExecutionReport::filled(
                taker.id,
                self.symbol,
                taker.side,
                taker.filled_qty,
                fill_qty,
                fill_price,
                taker.remaining(),
                taker_complete,
                ts,
            ));

            let maker_complete = maker.remaining().is_zero();
            fx.push_report(ExecutionReport::filled(
                maker.id,
                self.symbol,
                maker.side,
                maker.filled_qty,
                fill_qty,
                fill_price,
                maker.remaining(),
                maker_complete,
                ts,
            ));

            if maker_complete {
                queue.pop_front();
                maker.state = OrderState::Filled;
            } else {
                maker.state = OrderState::PartiallyFilled;
            }
            let level_now_empty = queue.is_empty();
            self.orders.insert(maker.id, maker);

            if level_now_empty {
                match taker.side {
                    Side::Buy => {
                        self.ask_levels.remove(&opp_price);
                    }
                    Side::Sell => {
                        self.bid_levels.remove(&opp_price);
                    }
                };
            }

            trace!(taker_id = ?taker.id, taker_remaining = ?taker.remaining(), "matched");
        }
    }

    /// Adds an order to the resting book and emits a `BookUpdate::Add`.
    fn rest_order(&mut self, order: Order, fx: &mut MatchEffects) {
        let oid = order.id;
        let side = order.side;
        let price = order.price;
        let remaining = order.remaining();

        let levels = match side {
            Side::Buy => &mut self.bid_levels,
            Side::Sell => &mut self.ask_levels,
        };
        levels.entry(price).or_default().push_back(oid);

        fx.push_book(BookUpdate::Add {
            side,
            price,
            qty: remaining,
        });

        let report = ExecutionReport {
            exec_type: if order.filled_qty.is_positive() {
                ExecType::PartialFill
            } else {
                ExecType::New
            },
            order_id: oid,
            symbol: order.symbol,
            side,
            cumulative_filled: order.filled_qty,
            last_fill_qty: Qty::zero(),
            last_fill_price: Price::zero(),
            remaining,
            reject_reason: None,
            ts: order.created_at,
        };
        // `New` was already emitted at accept time; only emit a sync report
        // when this is a partially-filled order coming to rest.
        if order.filled_qty.is_positive() {
            fx.push_report(report);
        }

        debug!(?oid, ?side, ?price, ?remaining, "order rested on book");

        self.orders.insert(oid, order);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_types::{ClientOrderId, OrderType, TimeInForce};

    fn sym() -> Symbol {
        Symbol::new("BTC-USD").unwrap()
    }

    fn mk_order(
        id: u64,
        client: &str,
        side: Side,
        ot: OrderType,
        price: i64,
        qty: i64,
    ) -> Order {
        Order::new(
            OrderId::from_raw(id),
            ClientOrderId::new(client).unwrap(),
            sym(),
            side,
            ot,
            TimeInForce::Gtc,
            Price::new(price),
            Qty::new(qty),
            Timestamp::from_nanos(id as i64),
        )
    }

    #[test]
    fn limit_buy_no_cross_rests() {
        let mut me = MatchingEngine::new(sym());
        let o = mk_order(1, "c1", Side::Buy, OrderType::Limit, 100, 10);
        let fx = me.place_order(o).unwrap();
        assert_eq!(fx.fills.len(), 0);
        assert_eq!(fx.book_updates.len(), 1);
        assert!(matches!(fx.book_updates[0], BookUpdate::Add { .. }));
        assert_eq!(me.best_bid().unwrap().0, Price::new(100));
        assert!(me.best_ask().is_none());
    }

    #[test]
    fn cross_executes_fill() {
        let mut me = MatchingEngine::new(sym());
        let s = mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 5);
        me.place_order(s).unwrap();
        assert_eq!(me.best_ask().unwrap().0, Price::new(110));

        let b = mk_order(2, "b1", Side::Buy, OrderType::Limit, 110, 5);
        let fx = me.place_order(b).unwrap();

        assert_eq!(fx.fills.len(), 1);
        assert_eq!(fx.fills[0].qty, Qty::new(5));
        assert_eq!(fx.fills[0].price, Price::new(110));
        assert!(me.best_ask().is_none());
    }

    #[test]
    fn partial_fill_rests_remainder() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 3))
            .unwrap();
        let fx = me
            .place_order(mk_order(2, "b1", Side::Buy, OrderType::Limit, 110, 5))
            .unwrap();

        assert_eq!(fx.fills.len(), 1);
        assert_eq!(fx.fills[0].qty, Qty::new(3));
        assert!(me.best_ask().is_none());
        assert_eq!(me.best_bid().unwrap().0, Price::new(110));
    }

    #[test]
    fn price_time_priority() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 5))
            .unwrap();
        me.place_order(mk_order(2, "s2", Side::Sell, OrderType::Limit, 110, 5))
            .unwrap();

        let fx = me
            .place_order(mk_order(3, "b1", Side::Buy, OrderType::Limit, 110, 5))
            .unwrap();

        assert_eq!(fx.fills.len(), 1);
        assert_eq!(fx.fills[0].maker_order_id, OrderId::from_raw(1));
    }

    #[test]
    fn price_priority_buy_walks_up() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 5))
            .unwrap();
        me.place_order(mk_order(2, "s2", Side::Sell, OrderType::Limit, 115, 5))
            .unwrap();

        let fx = me
            .place_order(mk_order(3, "b1", Side::Buy, OrderType::Limit, 115, 8))
            .unwrap();

        assert_eq!(fx.fills.len(), 2);
        assert_eq!(fx.fills[0].price, Price::new(110));
        assert_eq!(fx.fills[0].qty, Qty::new(5));
        assert_eq!(fx.fills[1].price, Price::new(115));
        assert_eq!(fx.fills[1].qty, Qty::new(3));
    }

    #[test]
    fn market_buy_consumes_until_empty() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 3))
            .unwrap();
        me.place_order(mk_order(2, "s2", Side::Sell, OrderType::Limit, 115, 2))
            .unwrap();
        let fx = me
            .place_order(mk_order(3, "b1", Side::Buy, OrderType::Market, 0, 10))
            .unwrap();
        let total: i64 = fx.fills.iter().map(|f| f.qty.raw()).sum();
        assert_eq!(total, 5);
        let canceled = fx
            .reports
            .iter()
            .any(|r| r.exec_type == ExecType::Canceled);
        assert!(canceled);
    }

    #[test]
    fn ioc_cancels_remainder() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 3))
            .unwrap();

        let mut ioc = mk_order(2, "b1", Side::Buy, OrderType::Ioc, 110, 10);
        ioc.tif = TimeInForce::Ioc;
        let fx = me.place_order(ioc).unwrap();
        let filled: i64 = fx.fills.iter().map(|f| f.qty.raw()).sum();
        assert_eq!(filled, 3);
        assert!(me.best_bid().is_none());
    }

    #[test]
    fn fok_all_or_nothing_rejects_when_insufficient() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 3))
            .unwrap();

        let mut fok = mk_order(2, "b1", Side::Buy, OrderType::Fok, 110, 10);
        fok.tif = TimeInForce::Fok;
        let fx = me.place_order(fok).unwrap();
        assert!(fx.fills.is_empty());
        assert!(fx
            .reports
            .iter()
            .any(|r| r.exec_type == ExecType::Rejected));
        assert_eq!(me.best_ask().unwrap().0, Price::new(110));
    }

    #[test]
    fn post_only_rejects_if_would_cross() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 3))
            .unwrap();
        let po = mk_order(2, "b1", Side::Buy, OrderType::PostOnly, 115, 3);
        let fx = me.place_order(po).unwrap();
        assert!(fx
            .reports
            .iter()
            .any(|r| r.exec_type == ExecType::Rejected
                && r.reject_reason == Some(RejectReason::PostOnlyWouldCross)));
    }

    #[test]
    fn cancel_removes_from_book() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "s1", Side::Sell, OrderType::Limit, 110, 5))
            .unwrap();
        assert!(me.best_ask().is_some());

        let fx = me.cancel(OrderId::from_raw(1), Timestamp::zero()).unwrap();
        assert!(fx
            .reports
            .iter()
            .any(|r| r.exec_type == ExecType::Canceled));
        assert!(me.best_ask().is_none());
    }

    #[test]
    fn duplicate_client_id_rejected() {
        let mut me = MatchingEngine::new(sym());
        me.place_order(mk_order(1, "same", Side::Buy, OrderType::Limit, 100, 5))
            .unwrap();
        let fx = me
            .place_order(mk_order(2, "same", Side::Buy, OrderType::Limit, 100, 5))
            .unwrap();
        assert!(fx
            .reports
            .iter()
            .any(|r| r.reject_reason == Some(RejectReason::DuplicateClientOrderId)));
    }

    use proptest::prelude::*;

    proptest! {
        #[test]
        fn qty_conservation(
            n_orders in 1usize..50,
            seed in any::<u64>(),
        ) {
            use rand::SeedableRng;
            use rand::Rng;
            let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(seed);
            let mut me = MatchingEngine::new(sym());

            let mut total_placed: i64 = 0;
            let mut total_filled_taker: i64 = 0;

            for i in 1..=n_orders as u64 {
                let side = if rng.gen_bool(0.5) { Side::Buy } else { Side::Sell };
                let px = rng.gen_range(95..=105);
                let q  = rng.gen_range(1..=10);
                let ord = mk_order(i, &format!("c{i}"), side, OrderType::Limit, px, q);
                total_placed += q;
                let fx = me.place_order(ord).unwrap();
                let this_taker_filled: i64 = fx.fills.iter().map(|f| f.qty.raw()).sum();
                total_filled_taker += this_taker_filled;
            }

            // Total taker fills cannot exceed total placed quantity.
            prop_assert!(total_filled_taker * 2 <= total_placed);
            // The book must not be crossed after matching.
            if let (Some((bid, _)), Some((ask, _))) = (me.best_bid(), me.best_ask()) {
                prop_assert!(bid < ask, "crossed: bid={:?} ask={:?}", bid, ask);
            }
        }
    }
}
