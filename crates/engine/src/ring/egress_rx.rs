//! Consumer half of the egress ring — drained by the control-plane action sender. Single consumer.
//! Thin wrapper over `rtrb`; nothing outside the ring modules names it.

use rtrb::Consumer;
use venue::OrderPlan;

/// The consumer side of the egress ring (control-plane side): the action sender drains it, signs,
/// and submits each plan to the venue.
pub struct EgressRx(Consumer<OrderPlan>);

impl EgressRx {
    pub(crate) fn new(consumer: Consumer<OrderPlan>) -> Self {
        Self(consumer)
    }

    /// Plans currently queued (ring occupancy) — a lagging action sender shows up here.
    pub fn occupancy(&self) -> usize {
        self.0.slots()
    }
}

impl Iterator for EgressRx {
    type Item = OrderPlan;

    /// Pop the next plan, or `None` if the ring is empty. Non-blocking.
    fn next(&mut self) -> Option<Self::Item> {
        self.0.pop().ok()
    }
}
