//! The `order` action — initial placement of one or more resting orders.

use serde::Serialize;

use crate::OrderWire;

/// An `order` action (HYPERLIQUID §5): `{type:"order", orders:[…], grouping:"na"}`. navier always
/// uses `grouping:"na"` — no TP/SL attachment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OrderAction {
    #[serde(rename = "type")]
    kind: &'static str,
    orders: Vec<OrderWire>,
    grouping: &'static str,
}

impl OrderAction {
    /// Place `orders` in one signed action.
    #[must_use]
    pub fn new(orders: Vec<OrderWire>) -> Self {
        Self {
            kind: "order",
            orders,
            grouping: "na",
        }
    }
}
