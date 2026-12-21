//! The outcome of gating one target book.

/// What the gate did to a target book: the most severe action it applied across all levels.
/// Severity-ordered, so a per-level pass folds to the book's verdict by taking the maximum.
/// Halting and killing belong to [`Posture`](crate::Posture), not the pre-trade gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Verdict {
    /// Every level was within all limits, emitted unchanged.
    #[default]
    Passed,
    /// A level price was moved inward or a single level's size reduced to fit a cap.
    Clamped,
    /// Sizes were shrunk proportionally to bring worst-case exposure to a binding cap.
    Scaled,
    /// At least one level was dropped (would breach a hard cap, or violated reduce-only).
    Vetoed,
}

impl Verdict {
    /// Escalate to the more severe of `self` and `other`.
    pub fn bump(&mut self, other: Verdict) {
        *self = (*self).max(other);
    }
}
