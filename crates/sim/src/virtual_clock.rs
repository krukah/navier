//! The replay-driven virtual [`Clock`] (RESEARCH §3).

use std::cell::Cell;
use std::rc::Rc;

use base::{Clock, MonoInstant};

/// The injected monotonic clock for replay: driven from the recorded monotonic stream so the
/// engine's notion of "now" advances exactly as it did live — same tick boundaries, same
/// ordering (RESEARCH §3). The replay source [`set`](VirtualClock::set)s it to each event's
/// recorded `t_mono` as it emits; every clone shares the same underlying instant, so the
/// source that advances time and the engine that reads it see one clock.
///
/// `Rc<Cell<…>>`-backed and single-threaded — correct for the in-process replay loop, where
/// the source and engine run on one thread (contrast the core-pinned TSC clock live).
#[derive(Clone, Default)]
pub struct VirtualClock(Rc<Cell<u64>>);

impl VirtualClock {
    /// A virtual clock anchored at `start` (typically the segment header's monotonic anchor).
    pub fn new(start: MonoInstant) -> Self {
        Self(Rc::new(Cell::new(start.nanos())))
    }

    /// Advance to a recorded instant. The recorded monotonic stream is non-decreasing by
    /// construction, so this never regresses; we clamp defensively rather than trust it.
    pub fn set(&self, t: MonoInstant) {
        self.0.set(self.0.get().max(t.nanos()));
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> MonoInstant {
        MonoInstant::new(self.0.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_one_instant_and_never_regress() {
        let clock = VirtualClock::new(MonoInstant::new(1_000));
        let view = clock.clone();
        assert_eq!(view.now(), MonoInstant::new(1_000));
        clock.set(MonoInstant::new(1_500));
        assert_eq!(view.now(), MonoInstant::new(1_500)); // the clone sees the advance
        clock.set(MonoInstant::new(1_200)); // a backwards stamp is clamped, not applied
        assert_eq!(view.now(), MonoInstant::new(1_500));
    }
}
