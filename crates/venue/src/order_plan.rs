//! The minimal set of venue primitives to reach the target book — the OMS egress unit.
//! SKETCH (ADR-0004).

use crate::order_action::OrderAction;

/// The minimal set of venue primitives to move the venue's resting orders to the
/// target book. Produced by the OMS, consumed by the venue implementation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderPlan {
    /// The ordered actions to apply this cycle.
    pub actions: Vec<OrderAction>,
}

impl OrderPlan {
    /// An empty plan (nothing to do this cycle).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Whether the plan has no actions.
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}
