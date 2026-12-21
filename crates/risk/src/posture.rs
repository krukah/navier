//! The trading posture — the connectivity / kill-switch state machine.

/// The "should we quote at all" layer above the per-trade [`RiskGate`](crate::RiskGate): connectivity
/// loss widens then halts quoting; a hard breach or operator kill stops it while cancels still
/// flow. Transitions never downgrade except via explicit recovery (`connected`/`reset`); variants
/// are severity-ordered, so `max` is "escalate".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Posture {
    /// Healthy — quote normally.
    #[default]
    Normal,
    /// Degraded connectivity (a disconnect, resync in progress) — widen quotes defensively.
    Widen,
    /// Stop placing/requoting (prolonged disconnect or a soft breach); cancels still flow.
    Halt,
    /// Emergency — cancel everything and stop (a hard risk breach or operator kill). Terminal
    /// until an explicit `reset`.
    Kill,
}

impl Posture {
    /// A healthy connection is (re)established and resynced: return to [`Normal`](Self::Normal) —
    /// unless killed, which is terminal until [`reset`](Self::reset).
    #[must_use]
    pub fn connected(self) -> Self {
        match self {
            Self::Kill => Self::Kill,
            _ => Self::Normal,
        }
    }

    /// Connectivity degraded: escalate to at least [`Widen`](Self::Widen).
    #[must_use]
    pub fn degraded(self) -> Self {
        self.max(Self::Widen)
    }

    /// Stop quoting: escalate to at least [`Halt`](Self::Halt) (a prolonged disconnect or soft breach).
    #[must_use]
    pub fn halted(self) -> Self {
        self.max(Self::Halt)
    }

    /// Emergency kill (hard breach / operator) — [`Kill`](Self::Kill), terminal until `reset`.
    #[must_use]
    pub fn killed(self) -> Self {
        Self::Kill
    }

    /// Operator reset: clear any posture back to [`Normal`](Self::Normal).
    #[must_use]
    pub fn reset(self) -> Self {
        Self::Normal
    }

    /// Whether to place/requote orders now — only [`Normal`](Self::Normal) or [`Widen`](Self::Widen).
    #[must_use]
    pub fn quoting(self) -> bool {
        matches!(self, Self::Normal | Self::Widen)
    }

    /// Whether to widen quotes defensively ([`Widen`](Self::Widen)).
    #[must_use]
    pub fn widening(self) -> bool {
        self == Self::Widen
    }

    /// Whether to cancel all resting orders now ([`Kill`](Self::Kill)).
    #[must_use]
    pub fn cancelling(self) -> bool {
        self == Self::Kill
    }

    /// Severity level for telemetry: 0 `Normal`, 1 `Widen`, 2 `Halt`, 3 `Kill`.
    #[must_use]
    pub fn severity(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Widen => 1,
            Self::Halt => 2,
            Self::Kill => 3,
        }
    }
}
