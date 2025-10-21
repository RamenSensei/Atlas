//! Order data types used by the matching engine.

use serde::{Deserialize, Serialize};

use core_types::{ClientOrderId, OrderId, OrderType, Price, Qty, Side, Symbol, TimeInForce, Timestamp};

/// An order from the engine's perspective.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    /// Server-assigned global id.
    pub id: OrderId,
    /// Client-provided id (idempotency key).
    pub client_id: ClientOrderId,
    /// Symbol.
    pub symbol: Symbol,
    /// Buy or sell.
    pub side: Side,
    /// Order type.
    pub order_type: OrderType,
    /// Time in force.
    pub tif: TimeInForce,
    /// Limit price (unused for `Market`).
    pub price: Price,
    /// Original requested quantity.
    pub qty: Qty,
    /// Cumulative filled quantity.
    pub filled_qty: Qty,
    /// Receive timestamp.
    pub created_at: Timestamp,
    /// Current lifecycle state.
    pub state: OrderState,
}

impl Order {
    /// Constructs a new order in the `New` state.
    #[must_use]
    pub fn new(
        id: OrderId,
        client_id: ClientOrderId,
        symbol: Symbol,
        side: Side,
        order_type: OrderType,
        tif: TimeInForce,
        price: Price,
        qty: Qty,
        created_at: Timestamp,
    ) -> Self {
        Self {
            id,
            client_id,
            symbol,
            side,
            order_type,
            tif,
            price,
            qty,
            filled_qty: Qty::zero(),
            created_at,
            state: OrderState::New,
        }
    }

    /// Returns the unfilled quantity.
    #[must_use]
    #[inline]
    pub fn remaining(&self) -> Qty {
        self.qty - self.filled_qty
    }

    /// Returns true if `filled_qty >= qty`.
    #[must_use]
    #[inline]
    pub fn is_fully_filled(&self) -> bool {
        self.filled_qty >= self.qty
    }

    /// Returns true if the order is eligible for matching or resting.
    #[must_use]
    #[inline]
    pub fn is_active(&self) -> bool {
        matches!(
            self.state,
            OrderState::New | OrderState::PartiallyFilled
        )
    }
}

/// Order lifecycle states.
///
/// ```text
/// New ──┬──> PartiallyFilled ──┬──> Filled
///       │                      │
///       ├──> Canceled  ────────┘
///       ├──> Rejected
///       └──> Expired
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OrderState {
    /// Accepted, no fills yet.
    New,
    /// Some quantity filled, some remaining.
    PartiallyFilled,
    /// Fully filled.
    Filled,
    /// Canceled.
    Canceled,
    /// Rejected.
    Rejected,
    /// Expired (TIF / GTD / IOC remainder).
    Expired,
}

impl OrderState {
    /// Returns true for terminal states (`Filled`, `Canceled`, `Rejected`,
    /// `Expired`).
    #[must_use]
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Filled | Self::Canceled | Self::Rejected | Self::Expired
        )
    }
}
