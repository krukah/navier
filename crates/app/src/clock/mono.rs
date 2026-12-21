//! Monotonic edge clock for stamping ingress events (Phase-1; the pinned engine's TSC
//! clock replaces it later).

use std::time::Instant;

use base::{Clock, MonoInstant};

#[derive(Clone, Copy)]
pub(crate) struct MonoClock {
    start: Instant,
}

impl MonoClock {
    pub(crate) fn new() -> Self {
        Self { start: Instant::now() }
    }

    const fn start(self) -> Instant {
        self.start
    }
}

impl Clock for MonoClock {
    fn now(&self) -> MonoInstant {
        MonoInstant::new(self.start().elapsed().as_nanos() as u64)
    }
}
