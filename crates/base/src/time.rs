//! Injectable time. The hot path reads monotonic time through [`Clock`] (TSC-backed in
//! prod, virtual in sim, mocked in tests) so decisions are deterministic and parity
//! holds; wall-clock ms is used *only at the edges* via [`WallClock`] (CONVENTIONS §3).

/// A monotonic instant in nanoseconds from an unspecified, monotonic epoch. The source
/// is opaque (TSC via `quanta` in prod; virtual in sim) — only differences are
/// meaningful, never the absolute value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonoInstant(pub u64);

impl MonoInstant {
    /// Nanoseconds elapsed since `earlier`, saturating at zero if `earlier` is later.
    pub fn saturating_nanos_since(self, earlier: MonoInstant) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

/// A wall-clock instant in Unix epoch milliseconds. Edge-only: nonces, `expiresAfter`,
/// `scheduleCancel` times, recorded timestamps — never inside a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WallMs(pub u64);

/// Monotonic time source for the hot path. Injectable so sim drives a virtual clock and
/// tests mock it; production reads the TSC (valid only because engine threads are
/// core-pinned). No syscall in-loop (CONVENTIONS §3).
pub trait Clock {
    /// The current monotonic instant.
    fn now_mono(&self) -> MonoInstant;
}

/// Wall-clock source, used only at the edges (CONVENTIONS §3).
pub trait WallClock {
    /// The current Unix epoch time in milliseconds.
    fn now_unix_ms(&self) -> WallMs;
}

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
