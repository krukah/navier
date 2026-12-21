//! Injected fixed replay latency.

use base::MonoInstant;

use super::LatencyModel;

/// Fixed per-side latency offsets (nanoseconds), the default [`LatencyModel`]: `action` delays an
/// `OrderPlan` reaching the venue, `feed` delays a venue event reaching the engine. The offsets
/// are injected, never baked in.
#[derive(Clone, Copy, Debug)]
pub struct Latency {
    action: u64,
    feed: u64,
}

impl Latency {
    /// Latency from fixed `action` and `feed` offsets (nanoseconds).
    #[must_use]
    pub fn new(action: u64, feed: u64) -> Self {
        Self { action, feed }
    }

    /// Zero latency — an idealized lower bound, useful as a baseline in tests.
    #[must_use]
    pub fn zero() -> Self {
        Self::new(0, 0)
    }

    const fn action(self) -> u64 {
        self.action
    }

    const fn feed(self) -> u64 {
        self.feed
    }
}

impl LatencyModel for Latency {
    fn acts_at(&self, emitted: MonoInstant) -> MonoInstant {
        MonoInstant::new(emitted.nanos().saturating_add(self.action()))
    }

    fn seen_at(&self, occurred: MonoInstant) -> MonoInstant {
        MonoInstant::new(occurred.nanos().saturating_add(self.feed()))
    }
}
