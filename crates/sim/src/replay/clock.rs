//! The replay-driven virtual [`Clock`].

use std::cell::Cell;
use std::rc::Rc;

use base::{Clock, MonoInstant};

/// The injected monotonic clock for replay, driven from the recorded stream so the engine's "now"
/// advances exactly as it did live. The source [`set`](VirtualClock::set)s it to each event's
/// `t_mono`; every clone shares one instant, so source and engine see one clock. `Rc<Cell<…>>`
/// and single-threaded: correct for the in-process replay loop.
#[derive(Clone, Default)]
pub struct VirtualClock(Rc<Cell<u64>>);

impl VirtualClock {
    /// A virtual clock anchored at `start` (typically the segment header's monotonic anchor).
    #[must_use]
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
