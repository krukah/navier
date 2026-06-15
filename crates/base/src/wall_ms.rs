//! The wall-clock-millisecond newtype, used only at the edges.

/// A wall-clock instant in Unix epoch milliseconds. Edge-only: nonces, `expiresAfter`,
/// `scheduleCancel` times, recorded timestamps — never inside a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WallMs(pub u64);
