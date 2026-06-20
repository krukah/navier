//! Consumer half of the ingress ring — drained by the engine. Single consumer. Thin
//! wrapper over `rtrb`; nothing outside the ring modules names it.

use rtrb::Consumer;
use venue::MarketEvent;

/// The consumer side of the ingress ring.
pub struct IngressRx(Consumer<MarketEvent>);

impl IngressRx {
    pub(crate) fn new(consumer: Consumer<MarketEvent>) -> Self {
        Self(consumer)
    }

    /// Pop the next event, or `None` if the ring is empty. Non-blocking.
    pub fn pop(&mut self) -> Option<MarketEvent> {
        self.0.pop().ok()
    }

    /// Events currently queued (ring occupancy) — the §7 backpressure early-warning the
    /// telemetry drain records (RUNTIME §10). Reading the consumer's slot count is wait-free.
    pub fn occupancy(&self) -> usize {
        self.0.slots()
    }
}
