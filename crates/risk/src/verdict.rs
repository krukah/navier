//! The outcome of gating one target book (RISK §1.1).

/// What the gate did to a target book, as the most severe action it applied across all levels
/// (RISK §1.1). Ordered by severity so a per-level pass can fold to the book's verdict by
/// taking the maximum. `Halt`/`Kill` (the posture state machine, RISK §5–6) are out of this
/// pre-trade-gate scope.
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
