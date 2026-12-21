//! Producer half of the telemetry ring.

use rtrb::{Producer, RingBuffer};

use super::iter_sample::*;
use super::sample_rx::*;

/// Producer half of the telemetry ring — held by the engine (single producer).
pub struct SampleTx(Producer<IterSample>);

impl SampleTx {
    /// Allocate the ring once at startup, returning the engine producer and the drain consumer.
    /// Size `capacity` for the worst-case samples between two drain passes.
    #[must_use]
    pub fn ring(capacity: usize) -> (Self, SampleRx) {
        let (producer, consumer) = RingBuffer::new(capacity);
        (Self(producer), SampleRx(consumer))
    }

    /// Push one sample. Wait-free; on a full ring the sample is **dropped**, since telemetry must
    /// never block the engine. Returns whether it was accepted, so a caller can count drops.
    pub fn push(&mut self, sample: IterSample) -> bool {
        self.0.push(sample).is_ok()
    }
}
