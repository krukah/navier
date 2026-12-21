use base::MonoInstant;

/// The replay latency model, a swappable seam: [`Latency`](crate::Latency) (fixed per-side
/// offsets) is the default; sampling recorded empirical distributions drops in behind it. Venue
/// RTT dominates the wire, so getting these delays right matters more than internal jitter.
pub trait LatencyModel {
    /// When the venue acts on an `OrderPlan` emitted at `emitted` (emit → venue acts).
    fn acts_at(&self, emitted: MonoInstant) -> MonoInstant;

    /// When the engine sees a venue event that occurred at `occurred` (occurred → engine sees).
    fn seen_at(&self, occurred: MonoInstant) -> MonoInstant;
}
