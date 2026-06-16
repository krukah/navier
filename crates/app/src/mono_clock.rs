//! Monotonic edge clock for stamping ingress events (Phase-1; the pinned engine's TSC
//! clock replaces it later — RUNTIME §3).

use std::time::Instant;

use base::{Clock, MonoInstant};

#[derive(Clone, Copy)]
pub(crate) struct MonoClock {
    start: Instant,
}

impl MonoClock {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Clock for MonoClock {
    fn now_mono(&self) -> MonoInstant {
        MonoInstant(self.start.elapsed().as_nanos() as u64)
    }
}
