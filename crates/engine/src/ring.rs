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

#[cfg(test)]
mod tests {
    use super::*;
    use base::{AssetId, MonoInstant, WallMs};
    use venue::MarketEvent;

    fn snapshot(asset: u32) -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: AssetId::new(asset),
            bids: Vec::new(),
            asks: Vec::new(),
            t_mono: MonoInstant::new(0),
            t_wall: WallMs::new(0),
        }
    }

    #[test]
    fn events_round_trip_in_order() {
        let (mut tx, mut rx) = ingress(4);
        tx.push(snapshot(0)).unwrap();
        tx.push(snapshot(1)).unwrap();
        assert!(
            matches!(rx.pop(), Some(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(0))
        );
        assert!(
            matches!(rx.pop(), Some(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(1))
        );
        assert!(rx.pop().is_none());
    }

    #[test]
    fn full_ring_hands_the_event_back() {
        let (mut tx, _rx) = ingress(1);
        tx.push(snapshot(0)).unwrap();
        assert!(tx.is_full());
        assert!(
            matches!(tx.push(snapshot(9)), Err(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(9))
        );
    }
}
