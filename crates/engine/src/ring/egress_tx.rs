//! Producer half of the egress ring — written by the engine spin loop. Single producer. Thin
//! wrapper over `rtrb` so the primitive stays swappable; nothing outside the ring modules names it.

use rtrb::{Producer, RingBuffer};
use venue::OrderPlan;

use crate::ring::EgressRx;

/// The producer side of the egress ring (engine → control plane).
pub struct EgressTx(Producer<OrderPlan>);

impl EgressTx {
    /// Allocate a ring with room for `capacity` plans once at startup, returning both halves.
    #[must_use]
    pub fn ring(capacity: usize) -> (Self, EgressRx) {
        let (producer, consumer) = RingBuffer::new(capacity);
        (Self(producer), EgressRx::new(consumer))
    }

    /// Push one plan toward the control plane. On a full ring the plan is handed back so the caller
    /// applies its backpressure policy (the action sender lagging is a connectivity-degraded signal,
    /// RISK). Non-blocking.
    pub fn push(&mut self, plan: OrderPlan) -> Result<(), OrderPlan> {
        self.0.push(plan).map_err(|rtrb::PushError::Full(plan)| plan)
    }

    /// Whether the ring currently has no free slots.
    pub fn is_full(&self) -> bool {
        self.0.is_full()
    }
}
