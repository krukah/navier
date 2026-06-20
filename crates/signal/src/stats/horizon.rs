//! The volatility horizons σ is computed at (SIGNALS §6.2).

/// The fixed set of volatility horizons, each its own EWMA accumulator (SIGNALS §6.2). σ is
/// **always** `(AssetId, Horizon)` — there is no default, horizonless σ; a call site names its
/// horizon, and the AS≡GLFT market maker shares the `Quote` horizon (settled, §6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Horizon {
    /// Seconds (sub-minute) — MM (GLFT) half-spread and skew.
    Quote,
    /// Tens of seconds to minutes — risk vol scaling and the hard vol ceiling.
    Risk,
    /// Minutes to the funding hour — CARRY's variance penalty.
    Carry,
}

impl Horizon {
    /// All horizons, in buffer order.
    pub const ALL: [Horizon; 3] = [Horizon::Quote, Horizon::Risk, Horizon::Carry];

    /// The dense buffer index for this horizon.
    pub fn index(self) -> usize {
        match self {
            Horizon::Quote => 0,
            Horizon::Risk => 1,
            Horizon::Carry => 2,
        }
    }
}
