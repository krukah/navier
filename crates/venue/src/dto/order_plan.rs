//! The minimal set of venue primitives to reach the target book — the OMS egress unit. A sketch.

use crate::dto::OrderAction;

/// The minimal set of venue primitives to move the venue's resting orders to the
/// target book. Produced by the OMS, consumed by the venue implementation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderPlan {
    actions: Vec<OrderAction>,
}

impl OrderPlan {
    /// A plan applying `actions` in order.
    #[must_use]
    pub fn new(actions: Vec<OrderAction>) -> Self {
        Self { actions }
    }

    /// An empty plan (nothing to do this cycle).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The ordered actions to apply this cycle.
    #[must_use]
    pub fn actions(&self) -> &[OrderAction] {
        &self.actions
    }

    /// Whether the plan has no actions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}

impl From<Vec<OrderAction>> for OrderPlan {
    fn from(actions: Vec<OrderAction>) -> Self {
        Self::new(actions)
    }
}
