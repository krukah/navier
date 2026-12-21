//! One spin-loop iteration's fixed-size telemetry sample.

use base::MonoInstant;

/// One spin-loop iteration's measurements: wall time, drained batch size, and ingress/egress ring
/// occupancy at the top of the iteration. `Copy`/POD, pushed by value and never allocated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IterSample {
    dur_ns: u64,
    batch: u16,
    ingress_occ: u16,
    egress_occ: u16,
}

impl IterSample {
    /// A sample from the iteration's start/end instants and ring readings. The duration
    /// saturates at zero, so a clock that appears to go backwards never panics.
    #[must_use]
    pub fn new(start: MonoInstant, end: MonoInstant, batch: u16, ingress_occ: u16, egress_occ: u16) -> Self {
        Self {
            dur_ns: end.saturating_nanos_since(start),
            batch,
            ingress_occ,
            egress_occ,
        }
    }

    /// Iteration wall time in nanoseconds.
    #[must_use]
    pub fn dur_ns(self) -> u64 {
        self.dur_ns
    }

    /// Events drained from the ingress ring this iteration.
    #[must_use]
    pub fn batch(self) -> u16 {
        self.batch
    }

    #[must_use]
    pub fn ingress_occ(self) -> u16 {
        self.ingress_occ
    }

    #[must_use]
    pub fn egress_occ(self) -> u16 {
        self.egress_occ
    }
}
