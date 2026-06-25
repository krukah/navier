//! Producer half of the telemetry ring (RUNTIME §10).

use super::iter_sample::*;
use rtrb::Producer;

/// Producer half of the telemetry ring — held by the engine (single producer).
pub struct SampleTx(pub(super) Producer<IterSample>);

impl SampleTx {
    /// Push one sample. Wait-free; on a full ring the sample is **dropped** (telemetry must
    /// never block the engine — RUNTIME §10). Returns whether it was accepted, so a caller
    /// that cares can count drops off the hot path.
    pub fn push(&mut self, sample: IterSample) -> bool {
        self.0.push(sample).is_ok()
    }
}
