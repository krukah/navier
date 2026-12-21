//! Producer half of the ingress ring — held by the control plane (e.g. the WS reader's
//! sink). Single producer. Thin wrapper over `rtrb` so the primitive stays swappable;
//! nothing outside the ring modules names `rtrb`.

use rtrb::{Producer, RingBuffer};
use venue::MarketEvent;

use crate::ring::IngressRx;

/// The producer side of the ingress ring.
pub struct IngressTx(Producer<MarketEvent>);

impl IngressTx {
    /// Allocate a ring with room for `capacity` events once at startup, returning both halves.
    #[must_use]
    pub fn ring(capacity: usize) -> (Self, IngressRx) {
        let (producer, consumer) = RingBuffer::new(capacity);
        (Self(producer), IngressRx::new(consumer))
    }

    /// Push one event. On a full ring the event is handed back so the caller applies its
    /// own backpressure policy (drop-oldest / coalesce / resnapshot, still
    /// open). Non-blocking.
    pub fn push(&mut self, event: MarketEvent) -> Result<(), MarketEvent> {
        self.0.push(event).map_err(|rtrb::PushError::Full(event)| event)
    }

    /// Whether the ring currently has no free slots.
    pub fn is_full(&self) -> bool {
        self.0.is_full()
    }
}
