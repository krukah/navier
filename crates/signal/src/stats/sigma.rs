//! Per-horizon realized volatility σ.

use base::MonoInstant;

use crate::stats::EwmaVol;
use crate::stats::Horizon;
use crate::stats::VolEstimator;

/// Realized volatility per [`Horizon`], each its own [`VolEstimator`] fed the same mid
/// log-returns. Mids are sampled on each touch change; all horizons see the same
/// returns and differ only by their decay half-life. σ is exposed in **price units**
/// (`√variance · mid`); sampling on mid (not microprice) is pinned so the microprice's
/// imbalance adjustment is not fed back into its own vol estimate.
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
        if let (Some(prev), Some(prev_t)) = (self.last_mid(), self.last_t())
            && mid > 0.0
            && prev > 0.0
        {
            let r = (mid / prev).ln();
            let dt = t.nanos().saturating_sub(prev_t.nanos());
            self.estimators_mut().iter_mut().for_each(|e| e.update(r, dt));
            *self.primed_mut() = true;
        }
        *self.last_mid_mut() = Some(mid);
        *self.last_t_mut() = Some(t);
    }

    /// σ for `horizon` in price units, or `None` until a return has been observed.
    pub fn sigma(&self, horizon: Horizon) -> Option<f64> {
        let mid = self.last_mid().filter(|_| self.primed())?;
        Some(self.estimators()[horizon.index()].variance().sqrt() * mid)
    }

    const fn estimators(&self) -> &[E; 3] {
        &self.estimators
    }

    fn estimators_mut(&mut self) -> &mut [E; 3] {
        &mut self.estimators
    }

    const fn last_mid(&self) -> Option<f64> {
        self.last_mid
    }

    fn last_mid_mut(&mut self) -> &mut Option<f64> {
        &mut self.last_mid
    }

    const fn last_t(&self) -> Option<MonoInstant> {
        self.last_t
    }

    fn last_t_mut(&mut self) -> &mut Option<MonoInstant> {
        &mut self.last_t
    }

    const fn primed(&self) -> bool {
        self.primed
    }

    fn primed_mut(&mut self) -> &mut bool {
        &mut self.primed
    }
}

impl Sigma<EwmaVol> {
    /// The default EWMA σ with the per-horizon half-lives (nanoseconds): `Quote`, `Risk`,
    /// `Carry` (priors `10s` / `60s` / `1800s`).
    #[must_use]
    pub fn ewma(quote: u64, risk: u64, carry: u64) -> Self {
        Self::new([EwmaVol::new(quote), EwmaVol::new(risk), EwmaVol::new(carry)])
    }
}
