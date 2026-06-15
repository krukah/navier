//! The monotonic-instant newtype read on the hot path.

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
