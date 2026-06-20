//! Per-horizon realized volatility σ (SIGNALS §6).

use base::MonoInstant;

use crate::ewma_vol::EwmaVol;
use crate::horizon::Horizon;
use crate::vol_estimator::VolEstimator;

/// Realized volatility per [`Horizon`], each its own [`VolEstimator`] fed the same mid
/// log-returns (SIGNALS §6). Mids are sampled on each touch change; all horizons see the same
/// returns and differ only by their decay half-life. σ is exposed in **price units**
/// (`√variance · mid`); sampling on mid (not microprice) is pinned so the microprice's
/// imbalance adjustment is not fed back into its own vol estimate (§6.1).
pub struct Sigma<E> {
    estimators: [E; 3],
    last_mid: Option<f64>,
    last_t: Option<MonoInstant>,
    primed: bool,
}

impl<E> Sigma<E>
where
    E: VolEstimator,
{
    /// Construct from one estimator per horizon, ordered as [`Horizon::ALL`]
    /// (`Quote`, `Risk`, `Carry`).
    pub fn new(estimators: [E; 3]) -> Self {
        Self {
            estimators,
            last_mid: None,
            last_t: None,
            primed: false,
        }
    }

    /// Sample the mid at engine time `t`: fold the log-return since the last sample into every
    /// horizon. The first sample only anchors the price (no return yet).
    pub fn update(&mut self, mid: f64, t: MonoInstant) {
        if let (Some(prev), Some(prev_t)) = (self.last_mid, self.last_t)
            && mid > 0.0
            && prev > 0.0
        {
            let r = (mid / prev).ln();
            let dt = t.nanos().saturating_sub(prev_t.nanos());
            self.estimators.iter_mut().for_each(|e| e.update(r, dt));
            self.primed = true;
        }
        self.last_mid = Some(mid);
        self.last_t = Some(t);
    }

    /// σ for `horizon` in price units, or `None` until a return has been observed.
    pub fn sigma(&self, horizon: Horizon) -> Option<f64> {
        let mid = self.last_mid.filter(|_| self.primed)?;
        Some(self.estimators[horizon.index()].variance().sqrt() * mid)
    }
}

impl Sigma<EwmaVol> {
    /// The default EWMA σ with the per-horizon half-lives (nanoseconds): `Quote`, `Risk`,
    /// `Carry` (SIGNALS §10 priors `10s` / `60s` / `1800s`).
    pub fn ewma(quote: u64, risk: u64, carry: u64) -> Self {
        Self::new([EwmaVol::new(quote), EwmaVol::new(risk), EwmaVol::new(carry)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000_000; // one second in nanos

    fn sigma() -> Sigma<EwmaVol> {
        Sigma::ewma(10 * S, 60 * S, 1800 * S)
    }

    #[test]
    fn no_sigma_before_a_return() {
        let mut s = sigma();
        s.update(100.0, MonoInstant::new(0));
        assert_eq!(s.sigma(Horizon::Quote), None);
    }

    #[test]
    fn one_return_seeds_price_unit_sigma() {
        let mut s = sigma();
        s.update(100.0, MonoInstant::new(0));
        s.update(101.0, MonoInstant::new(S));
        // σ_return = |ln(1.01)|, σ_price = σ_return · mid.
        let want = (101.0_f64 / 100.0).ln().abs() * 101.0;
        assert!((s.sigma(Horizon::Quote).unwrap() - want).abs() <= 1e-9);
        // All horizons equal on the seed (the first return ignores λ).
        assert_eq!(s.sigma(Horizon::Quote), s.sigma(Horizon::Carry));
    }

    #[test]
    fn shorter_halflife_weights_the_recent_move_more() {
        // A small move then a larger move 10s later: the short (Quote) horizon weights the
        // recent larger return more than the long (Carry) horizon → higher σ.
        let mut s = sigma();
        s.update(100.0, MonoInstant::new(0));
        s.update(101.0, MonoInstant::new(S)); // small return, seeds all
        s.update(104.0, MonoInstant::new(11 * S)); // larger return, dt = 10s
        assert!(s.sigma(Horizon::Quote).unwrap() > s.sigma(Horizon::Carry).unwrap());
    }
}
