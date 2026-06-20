//! Hot-path telemetry types and the engine→drain SPSC ring (RUNTIME §10).
//!
//! The spin loop measures one iteration and pushes a fixed-size [`IterSample`] onto this
//! ring — wait-free, `Copy`, no allocation, no lock, no syscall. A low-priority [`crate::Drain`]
//! consumes off-core. Telemetry is best-effort: a full ring **drops** the sample rather than
//! ever blocking or back-pressuring the engine. Thin `rtrb` wrapper, mirroring
//! `engine/src/ring.rs`, so the primitive stays swappable.

use base::MonoInstant;
use rtrb::Consumer;
use rtrb::Producer;
use rtrb::RingBuffer;

/// One spin-loop iteration's measurements. `Copy`/POD — pushed by value, never dropped or
/// allocated. Fields are the §7/§9/§10 watch-list: iteration latency, drained batch size,
/// and ingress/egress ring occupancy at the top of the iteration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IterSample {
    /// Iteration wall time in nanoseconds (TSC delta via the engine `Clock`).
    pub dur_ns: u64,
    /// Events drained from the ingress ring this iteration.
    pub batch: u16,
    /// Ingress ring occupancy observed at the top of the iteration.
    pub ingress_occ: u16,
    /// Egress ring occupancy observed at the top of the iteration.
    pub egress_occ: u16,
}

impl IterSample {
    /// Build a sample from the iteration's start/end engine instants and ring readings. The
    /// duration is `end - start` saturating at zero (a clock that appears to go backwards
    /// yields 0, never a panic).
    pub fn new(
        start: MonoInstant,
        end: MonoInstant,
        batch: u16,
        ingress_occ: u16,
        egress_occ: u16,
    ) -> Self {
        Self {
            dur_ns: end.saturating_nanos_since(start),
            batch,
            ingress_occ,
            egress_occ,
        }
    }
}

/// Producer half of the telemetry ring — held by the engine (single producer).
pub struct SampleTx(Producer<IterSample>);

impl SampleTx {
    /// Push one sample. Wait-free; on a full ring the sample is **dropped** (telemetry must
    /// never block the engine — RUNTIME §10). Returns whether it was accepted, so a caller
    /// that cares can count drops off the hot path.
    pub fn push(&mut self, sample: IterSample) -> bool {
        self.0.push(sample).is_ok()
    }
}

/// Consumer half of the telemetry ring — held by the [`crate::Drain`] (single consumer).
pub struct SampleRx(Consumer<IterSample>);

impl SampleRx {
    /// Pop one queued sample, or `None` when the ring is empty.
    pub fn pop(&mut self) -> Option<IterSample> {
        self.0.pop().ok()
    }
}

/// Allocate the telemetry ring once at startup, returning the engine producer and the drain
/// consumer. `capacity` is sized for the worst-case samples between two drain passes.
pub fn telemetry_ring(capacity: usize) -> (SampleTx, SampleRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (SampleTx(producer), SampleRx(consumer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_duration_is_end_minus_start_saturating() {
        let s = IterSample::new(MonoInstant::new(100), MonoInstant::new(450), 7, 3, 1);
        assert_eq!(s.dur_ns, 350);
        assert_eq!(s.batch, 7);
        // A backwards clock saturates to zero rather than underflowing.
        assert_eq!(
            IterSample::new(MonoInstant::new(450), MonoInstant::new(100), 0, 0, 0).dur_ns,
            0
        );
    }

    #[test]
    fn ring_round_trips_samples_in_order_then_empties() {
        let (mut tx, mut rx) = telemetry_ring(4);
        assert!(tx.push(IterSample::new(
            MonoInstant::new(0),
            MonoInstant::new(10),
            1,
            0,
            0
        )));
        assert!(tx.push(IterSample::new(
            MonoInstant::new(0),
            MonoInstant::new(20),
            2,
            0,
            0
        )));
        assert_eq!(rx.pop().map(|s| s.dur_ns), Some(10));
        assert_eq!(rx.pop().map(|s| s.dur_ns), Some(20));
        assert_eq!(rx.pop(), None);
    }

    #[test]
    fn full_ring_drops_rather_than_blocks() {
        let (mut tx, _rx) = telemetry_ring(1);
        assert!(tx.push(IterSample::default()));
        assert!(
            !tx.push(IterSample::default()),
            "second push must drop, not block"
        );
    }
}
