//! The fee seam and its impls (RESEARCH §3.1).

use base::Exec;

mod flat;

pub use flat::*;

/// The maker/taker fee schedule — a swappable seam (RESEARCH §3.1). [`Fees`] (flat signed
/// rates) is the default; a volume-tiered schedule is a drop-in behind this trait. Fees are
/// sim `PnL` accounting (off the order path), so `f64` is appropriate; the sign convention is
/// positive = fee paid, negative = rebate received.
pub trait FeeModel {
    /// Fee for a maker fill of `exec` (negative ⇒ rebate received).
    fn maker_fee(&self, exec: Exec) -> f64;

    /// Fee for a taker fill of `exec`.
    fn taker_fee(&self, exec: Exec) -> f64;
}
