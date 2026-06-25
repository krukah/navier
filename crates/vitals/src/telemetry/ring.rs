//! Telemetry-ring constructor pairing [`SampleTx`]/[`SampleRx`] (RUNTIME §10).

use super::sample_rx::*;
use super::sample_tx::*;
use rtrb::RingBuffer;

/// Allocate the telemetry ring once at startup, returning the engine producer and the drain
/// consumer. `capacity` is sized for the worst-case samples between two drain passes.
pub fn telemetry_ring(capacity: usize) -> (SampleTx, SampleRx) {
    let (producer, consumer) = RingBuffer::new(capacity);
    (SampleTx(producer), SampleRx(consumer))
}
