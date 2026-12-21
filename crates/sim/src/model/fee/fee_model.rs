use base::Exec;

/// The maker/taker fee schedule, a swappable seam: [`Fees`](crate::Fees) (flat signed rates) is
/// the default; a volume-tiered schedule drops in behind it. Sim `PnL` accounting is off the order
/// path, so `f64` is fine. Sign: positive = fee paid, negative = rebate received.
pub trait FeeModel {
    /// Fee for a maker fill of `exec` (negative ⇒ rebate received).
    fn maker_fee(&self, exec: Exec) -> f64;

    /// Fee for a taker fill of `exec`.
    fn taker_fee(&self, exec: Exec) -> f64;
}
