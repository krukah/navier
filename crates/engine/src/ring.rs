//! The ingress SPSC ring constructor: the async↔sync boundary between the control plane
//! (producer) and the engine consumer (RUNTIME §1). A thin `rtrb`-backed wrapper so the
//! primitive stays swappable (disruptor/hand-rolled) without touching callers.
//!
//! Phase-1 note: `MarketEvent::L2Snapshot` carries `Vec`s, so moving one through the ring
//! is not yet alloc-free. The POD/pre-owned-payload optimization (RUNTIME) is deferred;
//! correctness of the boundary comes first.

use rtrb::RingBuffer;

use crate::ingress_rx::IngressRx;
use crate::ingress_tx::IngressTx;

/// Create an ingress ring with room for `capacity` events, returning the producer
/// (control-plane side) and consumer (engine side). Allocated once at startup.
pub fn ingress(capacity: usize) -> (IngressTx, IngressRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (IngressTx::new(producer), IngressRx::new(consumer))
}
