//! A hand-advanced [`Clock`] for tests and sim warm-up.

use crate::clock::Clock;
use crate::mono_instant::MonoInstant;

/// A hand-advanced [`Clock`] for tests and sim warm-up. Time only moves when
/// [`ManualClock::advance`] or [`ManualClock::set`] is called, so decision sequences
/// are fully reproducible.
#[derive(Clone, Debug, Default)]
pub struct ManualClock {
    nanos: std::cell::Cell<u64>,
}

impl ManualClock {
    /// A manual clock starting at `nanos`.
    pub fn new(nanos: u64) -> Self {
        Self {
            nanos: std::cell::Cell::new(nanos),
        }
    }

    /// Advance the clock by `delta_nanos`.
    pub fn advance(&self, delta_nanos: u64) {
        self.nanos.set(self.nanos.get().saturating_add(delta_nanos));
    }

    /// Set the clock to an absolute `nanos`.
    pub fn set(&self, nanos: u64) {
        self.nanos.set(nanos);
    }
}

impl Clock for ManualClock {
    fn now_mono(&self) -> MonoInstant {
        MonoInstant(self.nanos.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_clock_advances_monotonically() {
        let c = ManualClock::new(1_000);
        assert_eq!(c.now_mono(), MonoInstant(1_000));
        c.advance(250);
        assert_eq!(c.now_mono(), MonoInstant(1_250));
        let t0 = MonoInstant(1_000);
        assert_eq!(c.now_mono().saturating_nanos_since(t0), 250);
        assert_eq!(t0.saturating_nanos_since(c.now_mono()), 0);
    }
}
