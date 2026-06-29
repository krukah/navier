//! The latency seam and its impls (RESEARCH §3.1).

use base::MonoInstant;

mod fixed;

pub use fixed::*;

/// The replay latency model — a swappable seam (RESEARCH §3.1). [`Latency`] (fixed per-side
/// offsets) is the default; sampling from recorded empirical distributions (per-instrument,
/// time-of-day-aware) is a drop-in behind this trait. Because venue RTT dominates the wire
/// (canon framing), getting these delays right matters far more than any internal-jitter
/// modeling.
pub trait LatencyModel {
    /// When the venue acts on an `OrderPlan` emitted at `emitted` (emit → venue acts).
    fn acts_at(&self, emitted: MonoInstant) -> MonoInstant;

    /// When the engine sees a venue event that occurred at `occurred` (occurred → engine sees).
    fn seen_at(&self, occurred: MonoInstant) -> MonoInstant;
}
