//! The monotonic-instant newtype read on the hot path.

/// A monotonic instant in nanoseconds from an unspecified, monotonic epoch. The source
/// is opaque (TSC via `quanta` in prod; virtual in sim) — only differences are
/// meaningful, never the absolute value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonoInstant(u64);

impl MonoInstant {
    /// A monotonic instant `nanos` nanoseconds from the (opaque) epoch.
    #[must_use]
    pub const fn new(nanos: u64) -> Self {
        Self(nanos)
    }

    /// The raw nanosecond count. Only differences are meaningful — the epoch is opaque.
    #[must_use]
    pub const fn nanos(self) -> u64 {
        self.0
    }

    /// Nanoseconds elapsed since `earlier`, saturating at zero if `earlier` is later.
    #[must_use]
    pub fn saturating_nanos_since(self, earlier: MonoInstant) -> u64 {
        self.nanos().saturating_sub(earlier.nanos())
    }
}
