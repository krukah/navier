//! A hand-advanced [`Clock`] for tests and sim warm-up.

use crate::time::Clock;
use crate::time::MonoInstant;

/// A hand-advanced [`Clock`] for tests and sim warm-up. Time only moves when
/// [`ManualClock::advance`] or [`ManualClock::set`] is called, so decision sequences
/// are fully reproducible.
#[derive(Clone, Debug, Default)]
pub struct ManualClock {
    nanos: std::cell::Cell<u64>,
}

impl ManualClock {
    /// A manual clock starting at `nanos`.
    #[must_use]
    pub fn new(nanos: u64) -> Self {
        Self {
            nanos: std::cell::Cell::new(nanos),
        }
    }

    /// Advance the clock by `delta_nanos`.
    pub fn advance(&self, delta_nanos: u64) {
        self.nanos().set(self.nanos().get().saturating_add(delta_nanos));
    }

    /// Set the clock to an absolute `nanos`.
    pub fn set(&self, nanos: u64) {
        self.nanos().set(nanos);
    }

    const fn nanos(&self) -> &std::cell::Cell<u64> {
        &self.nanos
    }
}

impl Clock for ManualClock {
    fn now(&self) -> MonoInstant {
        MonoInstant::new(self.nanos().get())
    }
}
