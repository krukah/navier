//! Injected replay latency (RESEARCH §3.1).

use base::MonoInstant;

/// The two latencies replay injects so a backtest cannot act on prices the market already
/// left (RESEARCH §3.1): `action` delays an `OrderPlan` reaching the venue (emit → venue
/// acts), `feed` delays a venue event reaching the engine (occurred → engine sees). Because
/// venue RTT dominates the wire (canon framing), getting these right matters far more than
/// any internal-jitter modeling.
///
/// Phase-default: fixed per-side offsets (nanoseconds). Sampling from the recorded empirical
/// distributions — per-instrument, time-of-day-aware — is calibration, deferred (§3.1); the
/// offsets are injected, never baked in.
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

    /// When the venue acts on an `OrderPlan` emitted at `emitted`.
    pub fn acts_at(&self, emitted: MonoInstant) -> MonoInstant {
        MonoInstant(emitted.0.saturating_add(self.action))
    }

    /// When the engine sees a venue event that occurred at `occurred`.
    pub fn seen_at(&self, occurred: MonoInstant) -> MonoInstant {
        MonoInstant(occurred.0.saturating_add(self.feed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_push_action_and_feed_times_forward() {
        let latency = Latency::new(50, 30);
        assert_eq!(latency.acts_at(MonoInstant(1_000)), MonoInstant(1_050));
        assert_eq!(latency.seen_at(MonoInstant(2_000)), MonoInstant(2_030));
    }

    #[test]
    fn zero_latency_is_the_identity() {
        let latency = Latency::zero();
        assert_eq!(latency.acts_at(MonoInstant(7)), MonoInstant(7));
        assert_eq!(latency.seen_at(MonoInstant(7)), MonoInstant(7));
    }
}
