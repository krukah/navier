//! The ingress SPSC ring: the async↔sync boundary between the control plane (producer)
//! and the engine consumer (RUNTIME §1). A thin wrapper over `rtrb` so the primitive
//! stays swappable (disruptor/hand-rolled) without touching callers (CONVENTIONS open
//! questions); nothing outside this module names `rtrb`.
//!
//! Phase-1 note: `MarketEvent::L2Snapshot` carries `Vec`s, so moving one through the ring
//! is not yet alloc-free. The POD/pre-owned-payload optimization (RUNTIME) is deferred;
//! correctness of the boundary comes first.

use rtrb::{Consumer, Producer, RingBuffer};
use venue::MarketEvent;

/// Create an ingress ring with room for `capacity` events, returning the producer
/// (control-plane side) and consumer (engine side). Allocated once at startup.
pub fn ingress(capacity: usize) -> (IngressTx, IngressRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (IngressTx(producer), IngressRx(consumer))
}

/// Producer half — held by the control plane (e.g. the WS reader's sink). Single producer.
pub struct IngressTx(Producer<MarketEvent>);

impl IngressTx {
    /// Push one event. On a full ring the event is handed back so the caller applies its
    /// own backpressure policy (drop-oldest / coalesce / resnapshot — an open question,
    /// RUNTIME). Non-blocking.
    pub fn push(&mut self, event: MarketEvent) -> Result<(), MarketEvent> {
        self.0
            .push(event)
            .map_err(|rtrb::PushError::Full(event)| event)
    }

    /// Whether the ring currently has no free slots.
    pub fn is_full(&self) -> bool {
        self.0.is_full()
    }
}

/// Consumer half — drained by the engine. Single consumer.
pub struct IngressRx(Consumer<MarketEvent>);

impl IngressRx {
    /// Pop the next event, or `None` if the ring is empty. Non-blocking.
    pub fn pop(&mut self) -> Option<MarketEvent> {
        self.0.pop().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{AssetId, MonoInstant, WallMs};

    fn snapshot(asset: u32) -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: AssetId::new(asset),
            bids: Vec::new(),
            asks: Vec::new(),
            t_mono: MonoInstant(0),
            t_wall: WallMs(0),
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
