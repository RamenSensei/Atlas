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
