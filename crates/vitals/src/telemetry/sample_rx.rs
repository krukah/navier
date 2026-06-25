//! Consumer half of the telemetry ring (RUNTIME §10).

use super::iter_sample::*;
use rtrb::Consumer;

/// Consumer half of the telemetry ring — held by the [`crate::Drain`] (single consumer).
pub struct SampleRx(pub(super) Consumer<IterSample>);

impl SampleRx {
    /// Pop one queued sample, or `None` when the ring is empty.
    pub fn pop(&mut self) -> Option<IterSample> {
        self.0.pop().ok()
    }
}
