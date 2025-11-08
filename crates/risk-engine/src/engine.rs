//! Rule registry and evaluator. `RiskEngine` holds a set of `RiskRule`
//! trait objects, sorts them by severity (Critical → Hard → Soft), and
//! short-circuits on the first rejection.

use std::collections::HashSet;

use tracing::debug;

use matching_engine::Order;

use crate::context::RiskContext;
use crate::error::RiskError;
use crate::rule::{RiskCheckResult, RiskRule, RuleId, Severity};

/// Final decision produced by the engine for a single order.
#[derive(Debug, Clone)]
pub enum Decision {
    /// Order passed; may carry warnings (audit only, not blocking).
    Approved {
        /// Warnings collected during evaluation.
        warnings: Vec<RiskCheckResult>,
    },
    /// Order was rejected.
    Rejected(RiskCheckResult),
}

impl Decision {
    /// Whether the order was rejected.
    #[must_use]
    pub fn is_rejected(&self) -> bool {
        matches!(self, Self::Rejected(_))
    }
}

/// Risk-rule engine.
pub struct RiskEngine {
    rules: Vec<Box<dyn RiskRule>>,
    registered_ids: HashSet<RuleId>,
}

impl Default for RiskEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RiskEngine {
    /// Create an empty engine.
    #[must_use]
    pub fn new() -> Self {
        Self {
            rules: Vec::new(),
            registered_ids: HashSet::new(),
        }
    }

    /// Register a rule.
    ///
    /// Returns `Err(DuplicateRuleId)` if the rule's id is already registered.
    pub fn register(&mut self, rule: Box<dyn RiskRule>) -> Result<(), RiskError> {
        let id = rule.id();
        if !self.registered_ids.insert(id) {
            return Err(RiskError::DuplicateRuleId(id.to_string()));
        }
        self.rules.push(rule);
        // Sort by severity: Critical first.
        self.rules.sort_by_key(|r| match r.severity() {
            Severity::Critical => 0,
            Severity::Hard => 1,
            Severity::Soft => 2,
        });
        Ok(())
    }

    /// Number of registered rules.
    #[must_use]
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// Evaluate an order against every registered rule.
    ///
    /// Rules are checked in (severity ASC, registration order). The first
    /// `Rejected` short-circuits; warnings accumulate without blocking.
    pub fn evaluate(&self, ctx: &RiskContext, order: &Order) -> Decision {
        let mut warnings = Vec::new();
        for rule in &self.rules {
            let r = rule.check(ctx, order);
            match r {
                RiskCheckResult::Approved => {}
                RiskCheckResult::Rejected { .. } => {
                    debug!(rule = rule.id(), "rule rejected");
                    return Decision::Rejected(r);
                }
                RiskCheckResult::Warning { .. } => {
                    debug!(rule = rule.id(), "rule warning");
                    warnings.push(r);
                }
            }
        }
        Decision::Approved { warnings }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_types::{
        ClientOrderId, OrderId, OrderType, Price, Qty, Side, Symbol, TimeInForce, Timestamp,
    };

    use crate::context::{MarketSnapshot, RiskContext};
    use crate::rules::{
        DailyLossLimit, FatFingerBand, KillSwitch, MaxOpenOrders, MaxOrderNotional, MaxOrderQty,
        MaxPosition,
    };

    fn sym() -> Symbol {
        Symbol::new("BTC-USD").unwrap()
    }

    fn order(side: Side, ot: OrderType, price: i64, qty: i64) -> Order {
        Order::new(
            OrderId::from_raw(1),
            ClientOrderId::new("c1").unwrap(),
            sym(),
            side,
            ot,
            TimeInForce::Gtc,
            Price::new(price),
            Qty::new(qty),
            Timestamp::zero(),
        )
    }

    #[test]
    fn max_order_qty_rejects_oversize() {
        let rule = MaxOrderQty {
            max_qty: Qty::new(100),
        };
        let ctx = RiskContext::new();
        let o = order(Side::Buy, OrderType::Limit, 100, 200);
        assert!(rule.check(&ctx, &o).is_rejected());

        let small = order(Side::Buy, OrderType::Limit, 100, 50);
        assert!(rule.check(&ctx, &small).is_approved());
    }

    #[test]
    fn max_notional_blocks_huge_order() {
        let rule = MaxOrderNotional {
            max_notional_raw: 1_000_000_000_000, // 1e12
        };
        let ctx = RiskContext::new();
        // 50000_e8 * 1_e8 = 5_e17 — well over the cap.
        let huge = order(Side::Buy, OrderType::Limit, 5_000_000_000_000, 100_000_000);
        assert!(rule.check(&ctx, &huge).is_rejected());
    }

    #[test]
    fn fat_finger_band_works() {
        let rule = FatFingerBand { band_bps: 500 }; // 5%
        let mut ctx = RiskContext::new();
        ctx.markets.insert(
            sym(),
            MarketSnapshot {
                best_bid: Some(Price::new(99)),
                best_ask: Some(Price::new(101)),
                mark_price: Some(Price::new(100)),
            },
        );

        // mid = 100, allowed band ±5 raw.
        let ok = order(Side::Buy, OrderType::Limit, 103, 1);
        assert!(rule.check(&ctx, &ok).is_approved());

        let bad = order(Side::Buy, OrderType::Limit, 200, 1);
        assert!(rule.check(&ctx, &bad).is_rejected());
    }

    #[test]
    fn max_position_blocks_overflow() {
        let rule = MaxPosition {
            max_abs_qty: Qty::new(10),
        };
        let mut ctx = RiskContext::new();
        ctx.positions.insert(
            sym(),
            crate::context::Position {
                net_qty: Qty::new(8),
                avg_cost: Price::new(100),
                realized_pnl: 0,
            },
        );

        // Already long 8; buying 5 more → projected=13 > 10.
        let too_much = order(Side::Buy, OrderType::Limit, 100, 5);
        assert!(rule.check(&ctx, &too_much).is_rejected());

        // Buying 2 is fine (projected=10).
        let ok = order(Side::Buy, OrderType::Limit, 100, 2);
        assert!(rule.check(&ctx, &ok).is_approved());
    }

    #[test]
    fn max_open_orders() {
        let rule = MaxOpenOrders { max: 5 };
        let mut ctx = RiskContext::new();
        ctx.open_orders.insert(sym(), 5);

        let o = order(Side::Buy, OrderType::Limit, 100, 1);
        assert!(rule.check(&ctx, &o).is_rejected());
    }

    #[test]
    fn daily_loss_limit() {
        let rule = DailyLossLimit {
            max_loss_raw: 1_000_000,
        };
        let mut ctx = RiskContext::new();
        ctx.daily_pnl_raw = -2_000_000;

        let o = order(Side::Buy, OrderType::Limit, 100, 1);
        assert!(rule.check(&ctx, &o).is_rejected());
    }

    #[test]
    fn kill_switch_blocks_all() {
        let rule = KillSwitch;
        let mut ctx = RiskContext::new();
        ctx.kill_switch_on = true;

        let o = order(Side::Buy, OrderType::Limit, 100, 1);
        let r = rule.check(&ctx, &o);
        assert!(r.is_rejected());
    }

    #[test]
    fn engine_evaluates_in_severity_order() {
        let mut engine = RiskEngine::new();
        engine
            .register(Box::new(MaxOrderQty {
                max_qty: Qty::new(100),
            }))
            .unwrap();
        engine.register(Box::new(KillSwitch)).unwrap();

        // KillSwitch is Critical and should run first.
        let mut ctx = RiskContext::new();
        ctx.kill_switch_on = true;
        let o = order(Side::Buy, OrderType::Limit, 100, 50);
        let d = engine.evaluate(&ctx, &o);
        match d {
            Decision::Rejected(RiskCheckResult::Rejected { rule_id, .. }) => {
                assert_eq!(rule_id, "KillSwitch");
            }
            _ => panic!("expected KillSwitch rejection"),
        }
    }

    #[test]
    fn engine_short_circuits_on_first_reject() {
        let mut engine = RiskEngine::new();
        engine
            .register(Box::new(MaxOrderQty {
                max_qty: Qty::new(10),
            }))
            .unwrap();
        engine
            .register(Box::new(MaxPosition {
                max_abs_qty: Qty::new(100),
            }))
            .unwrap();

        let ctx = RiskContext::new();
        // qty=20 > MaxOrderQty(10); reject at MaxOrderQty.
        let o = order(Side::Buy, OrderType::Limit, 100, 20);
        let d = engine.evaluate(&ctx, &o);
        match d {
            Decision::Rejected(RiskCheckResult::Rejected { rule_id, .. }) => {
                assert_eq!(rule_id, "MaxOrderQty");
            }
            _ => panic!("expected reject"),
        }
    }

    #[test]
    fn engine_approves_safe_order() {
        let mut engine = RiskEngine::new();
        engine
            .register(Box::new(MaxOrderQty {
                max_qty: Qty::new(1000),
            }))
            .unwrap();

        let ctx = RiskContext::new();
        let o = order(Side::Buy, OrderType::Limit, 100, 10);
        let d = engine.evaluate(&ctx, &o);
        assert!(matches!(d, Decision::Approved { .. }));
    }

    #[test]
    fn engine_rejects_duplicate_rule_id() {
        let mut engine = RiskEngine::new();
        engine
            .register(Box::new(MaxOrderQty {
                max_qty: Qty::new(1000),
            }))
            .unwrap();
        let r = engine.register(Box::new(MaxOrderQty {
            max_qty: Qty::new(500),
        }));
        assert!(r.is_err());
    }

    #[test]
    fn position_tracks_buys_and_sells() {
        let mut ctx = RiskContext::new();
        // Buy 10 @ 100
        ctx.apply_fill(sym(), Side::Buy, Price::new(100), Qty::new(10));
        let p = ctx.position(&sym());
        assert_eq!(p.net_qty, Qty::new(10));
        assert_eq!(p.avg_cost, Price::new(100));
        assert_eq!(p.realized_pnl, 0);

        // Buy 10 @ 120 → avg cost = (10*100 + 10*120)/20 = 110
        ctx.apply_fill(sym(), Side::Buy, Price::new(120), Qty::new(10));
        let p = ctx.position(&sym());
        assert_eq!(p.net_qty, Qty::new(20));
        assert_eq!(p.avg_cost, Price::new(110));

        // Sell 5 @ 130 → realized = 5*(130-110)*sign(long=+1) = +100
        ctx.apply_fill(sym(), Side::Sell, Price::new(130), Qty::new(5));
        let p = ctx.position(&sym());
        assert_eq!(p.net_qty, Qty::new(15));
        assert_eq!(p.realized_pnl, 100);
        assert_eq!(ctx.daily_pnl_raw, 100);
    }
}
