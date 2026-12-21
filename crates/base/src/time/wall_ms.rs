//! The wall-clock-millisecond newtype, used only at the edges.

/// A wall-clock instant in Unix epoch milliseconds. Edge-only: nonces, `expiresAfter`,
/// `scheduleCancel` times, recorded timestamps — never inside a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WallMs(u64);

impl WallMs {
    /// A wall-clock instant `millis` Unix-epoch milliseconds from the epoch.
    #[must_use]
    pub const fn new(millis: u64) -> Self {
        Self(millis)
    }

    /// The Unix-epoch millisecond count.
    #[must_use]
    pub const fn millis(self) -> u64 {
        self.0
    }
}
