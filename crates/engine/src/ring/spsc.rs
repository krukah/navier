//! The SPSC ring constructors: the two async↔sync boundaries (RUNTIME §1). The **ingress** ring is
//! control plane (producer) → engine (consumer); the **egress** ring is engine (producer) → control
//! plane (consumer). Thin `rtrb`-backed wrappers so the primitive stays swappable (disruptor/
//! hand-rolled) without touching callers.
//!
//! Phase-1 note: `MarketEvent::L2Snapshot` and `OrderPlan` carry `Vec`s, so moving one through a
//! ring is not yet alloc-free. The POD/pre-owned-payload optimization (RUNTIME) is deferred;
//! correctness of the boundary comes first.

use rtrb::RingBuffer;

use crate::ring::EgressRx;
use crate::ring::EgressTx;
use crate::ring::FeedbackRx;
use crate::ring::FeedbackTx;
use crate::ring::IngressRx;
use crate::ring::IngressTx;

/// Create an ingress ring with room for `capacity` events, returning the producer
/// (control-plane side) and consumer (engine side). Allocated once at startup.
pub fn ingress(capacity: usize) -> (IngressTx, IngressRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (IngressTx::new(producer), IngressRx::new(consumer))
}

/// Create an egress ring with room for `capacity` plans, returning the producer (engine spin loop)
/// and consumer (control-plane action sender). Allocated once at startup.
pub fn egress(capacity: usize) -> (EgressTx, EgressRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (EgressTx::new(producer), EgressRx::new(consumer))
}

/// Create a feedback ring with room for `capacity` [`EngineFeedback`](venue::EngineFeedback)
/// messages, returning the producer (control plane) and consumer (engine spin loop). Allocated
/// once at startup.
pub fn feedback(capacity: usize) -> (FeedbackTx, FeedbackRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (FeedbackTx::new(producer), FeedbackRx::new(consumer))
}
