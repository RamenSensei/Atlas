//! Built-in risk rules.
//!
//! Each rule implements [`RiskRule`] and can be registered with the
//! `RiskEngine`. Rules carry a stable id (audit/metrics), a [`Severity`]
//! tier, and a pure `check` function.

use core_types::{OrderType, Qty, RejectReason, Side};
use matching_engine::Order;

use crate::context::RiskContext;
use crate::rule::{RiskCheckResult, RiskRule, RuleId, Severity};

#[inline]
fn reject(
    rule_id: RuleId,
    reason: RejectReason,
    detail: impl Into<String>,
) -> RiskCheckResult {
    RiskCheckResult::Rejected {
        rule_id,
        reason,
        detail: detail.into(),
    }
}

/// Caps the quantity of a single order at `max_qty`.
pub struct MaxOrderQty {
    /// Quantity cap (raw qty).
    pub max_qty: Qty,
}

impl RiskRule for MaxOrderQty {
    fn id(&self) -> RuleId {
        "MaxOrderQty"
    }
    fn severity(&self) -> Severity {
        Severity::Hard
    }
    fn check(&self, _ctx: &RiskContext, order: &Order) -> RiskCheckResult {
        if order.qty > self.max_qty {
            reject(
                self.id(),
                RejectReason::QtyTooLarge,
                format!("qty={} > max={}", order.qty.raw(), self.max_qty.raw()),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}

/// Caps the notional (`price × qty`) of a single order at `max_notional_raw`
/// (scale=8 × scale=8 product, i.e. scale=16).
pub struct MaxOrderNotional {
    /// Notional cap (raw, `price.raw × qty.raw`, scale=16).
    pub max_notional_raw: i128,
}

impl RiskRule for MaxOrderNotional {
    fn id(&self) -> RuleId {
        "MaxOrderNotional"
    }
    fn severity(&self) -> Severity {
        Severity::Hard
    }
    fn check(&self, _ctx: &RiskContext, order: &Order) -> RiskCheckResult {
        // Market orders have no price; delegated to MaxOrderQty.
        if matches!(order.order_type, OrderType::Market) {
            return RiskCheckResult::Approved;
        }
        let notional = i128::from(order.price.raw()) * i128::from(order.qty.raw());
        if notional > self.max_notional_raw {
            reject(
                self.id(),
                RejectReason::OverMaxNotional,
                format!("notional={notional} > max={}", self.max_notional_raw),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}

/// Caps the count of resting orders per symbol at `max`.
pub struct MaxOpenOrders {
    /// Open-order cap.
    pub max: u32,
}

impl RiskRule for MaxOpenOrders {
    fn id(&self) -> RuleId {
        "MaxOpenOrders"
    }
    fn severity(&self) -> Severity {
        Severity::Hard
    }
    fn check(&self, ctx: &RiskContext, order: &Order) -> RiskCheckResult {
        let cur = ctx.open_count(&order.symbol);
        if cur >= self.max {
            reject(
                self.id(),
                RejectReason::QtyTooLarge,
                format!("open_orders={cur} >= max={}", self.max),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}

/// Rejects orders whose price deviates from the mid by more than `band_bps`
/// basis points (1 bps = 1/10_000).
pub struct FatFingerBand {
    /// Allowed deviation in bps (e.g. 1000 = 10%).
    pub band_bps: i64,
}

impl RiskRule for FatFingerBand {
    fn id(&self) -> RuleId {
        "FatFingerBand"
    }
    fn severity(&self) -> Severity {
        Severity::Hard
    }
    fn check(&self, ctx: &RiskContext, order: &Order) -> RiskCheckResult {
        // Market orders have no price.
        if matches!(order.order_type, OrderType::Market) {
            return RiskCheckResult::Approved;
        }
        let snap = ctx.market(&order.symbol);
        let Some(mid) = snap.mid() else {
            // No market snapshot: allow (alternative: reject for strictness).
            return RiskCheckResult::Approved;
        };
        if mid.is_zero() {
            return RiskCheckResult::Approved;
        }
        // deviation_bps = |price - mid| / mid * 10_000
        let diff = (order.price.raw() - mid.raw()).abs();
        let bps = (i128::from(diff) * 10_000) / i128::from(mid.raw());
        if bps > i128::from(self.band_bps) {
            reject(
                self.id(),
                RejectReason::PriceOutOfBand,
                format!(
                    "price={} deviates from mid={} by {}bps > {}bps",
                    order.price.raw(),
                    mid.raw(),
                    bps,
                    self.band_bps
                ),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}

/// Caps the absolute net position per symbol at `max_abs_qty` (raw qty).
pub struct MaxPosition {
    /// Position cap (raw qty).
    pub max_abs_qty: Qty,
}

impl RiskRule for MaxPosition {
    fn id(&self) -> RuleId {
        "MaxPosition"
    }
    fn severity(&self) -> Severity {
        Severity::Hard
    }
    fn check(&self, ctx: &RiskContext, order: &Order) -> RiskCheckResult {
        let pos = ctx.position(&order.symbol);
        let signed = match order.side {
            Side::Buy => order.qty.raw(),
            Side::Sell => -order.qty.raw(),
        };
        let projected = pos.net_qty.raw() + signed;
        if projected.abs() > self.max_abs_qty.raw() {
            reject(
                self.id(),
                RejectReason::OverMaxPosition,
                format!(
                    "projected_position={projected} > max_abs={}",
                    self.max_abs_qty.raw()
                ),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}

/// Rejects all orders when cumulative daily PnL is below `-max_loss_raw`.
pub struct DailyLossLimit {
    /// Loss cap (raw; positive value, treated as a negative threshold).
    pub max_loss_raw: i128,
}

impl RiskRule for DailyLossLimit {
    fn id(&self) -> RuleId {
        "DailyLossLimit"
    }
    fn severity(&self) -> Severity {
        Severity::Critical
    }
    fn check(&self, ctx: &RiskContext, _order: &Order) -> RiskCheckResult {
        if ctx.daily_pnl_raw < -self.max_loss_raw {
            reject(
                self.id(),
                RejectReason::DailyLossExceeded,
                format!(
                    "daily_pnl={} < -max_loss={}",
                    ctx.daily_pnl_raw, self.max_loss_raw
                ),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}

/// Rejects every order while `ctx.kill_switch_on` is true.
pub struct KillSwitch;

impl RiskRule for KillSwitch {
    fn id(&self) -> RuleId {
        "KillSwitch"
    }
    fn severity(&self) -> Severity {
        Severity::Critical
    }
    fn check(&self, ctx: &RiskContext, _order: &Order) -> RiskCheckResult {
        if ctx.kill_switch_on {
            reject(
                self.id(),
                RejectReason::KillSwitchActive,
                "kill switch is on".to_string(),
            )
        } else {
            RiskCheckResult::Approved
        }
    }
}
