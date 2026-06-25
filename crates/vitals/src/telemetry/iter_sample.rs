//! One spin-loop iteration's fixed-size telemetry sample (RUNTIME §10).

use base::MonoInstant;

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
