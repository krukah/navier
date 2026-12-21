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
}

impl Clock for MonoClock {
    fn now(&self) -> MonoInstant {
        MonoInstant::new(u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX))
    }
}
