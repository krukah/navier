//! Injected replay latency (RESEARCH §3.1).

use base::MonoInstant;

use crate::latency_model::LatencyModel;

/// Fixed per-side latency offsets (nanoseconds) — the default [`LatencyModel`] (RESEARCH
/// §3.1): `action` delays an `OrderPlan` reaching the venue, `feed` delays a venue event
/// reaching the engine. Sampling from recorded empirical distributions (per-instrument,
/// time-of-day-aware) is a drop-in behind the trait, deferred (§3.1); the offsets are
/// injected, never baked in.
#[derive(Clone, Copy, Debug)]
pub struct Latency {
    action: u64,
    feed: u64,
}

impl Latency {
    /// Latency from fixed `action` and `feed` offsets (nanoseconds).
    pub fn new(action: u64, feed: u64) -> Self {
        Self { action, feed }
    }

    /// Zero latency — an idealized lower bound, useful as a baseline in tests.
    pub fn zero() -> Self {
        Self::new(0, 0)
    }
}

impl LatencyModel for Latency {
    fn acts_at(&self, emitted: MonoInstant) -> MonoInstant {
        MonoInstant::new(emitted.nanos().saturating_add(self.action))
    }

    fn seen_at(&self, occurred: MonoInstant) -> MonoInstant {
        MonoInstant::new(occurred.nanos().saturating_add(self.feed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_push_action_and_feed_times_forward() {
        let latency = Latency::new(50, 30);
        assert_eq!(
            latency.acts_at(MonoInstant::new(1_000)),
            MonoInstant::new(1_050)
        );
        assert_eq!(
            latency.seen_at(MonoInstant::new(2_000)),
            MonoInstant::new(2_030)
        );
    }

    #[test]
    fn zero_latency_is_the_identity() {
        let latency = Latency::zero();
        assert_eq!(latency.acts_at(MonoInstant::new(7)), MonoInstant::new(7));
        assert_eq!(latency.seen_at(MonoInstant::new(7)), MonoInstant::new(7));
    }
}
