//! Time-aware EWMA volatility — the default [`VolEstimator`].

use crate::stats::VolEstimator;

/// An exponentially-weighted moving variance of log-returns with **time-aware** decay
///: `v ← λ·v + (1−λ)·r²`, `λ = 2^(−Δt/halflife)` — a true half-life (`λ = ½`
/// at `Δt = halflife`) that stays correct under the irregular spacing of event-sampled mids
/// (deterministic given the event stream). Seeded from the first return so it does not
/// underweight early data. `halflife` (the horizon's, a prior) is in nanoseconds.
#[derive(Clone, Copy, Debug)]
pub struct EwmaVol {
    halflife: f64,
    v: f64,
    primed: bool,
}

impl EwmaVol {
    /// An estimator with the given `halflife` (nanoseconds).
    #[must_use]
    pub fn new(halflife: u64) -> Self {
        Self {
            halflife: Self::nanos(halflife),
            v: 0.0,
            primed: false,
        }
    }

    fn nanos(n: u64) -> f64 {
        n as f64
    }

    const fn halflife(self) -> f64 {
        self.halflife
    }

    const fn primed(self) -> bool {
        self.primed
    }

    fn primed_mut(&mut self) -> &mut bool {
        &mut self.primed
    }

    const fn v(self) -> f64 {
        self.v
    }

    fn v_mut(&mut self) -> &mut f64 {
        &mut self.v
    }
}

impl VolEstimator for EwmaVol {
    fn update(&mut self, log_return: f64, dt: u64) {
        let r2 = log_return * log_return;
        if !self.primed() {
            *self.v_mut() = r2;
            *self.primed_mut() = true;
            return;
        }
        let lambda = 2f64.powf(-Self::nanos(dt) / self.halflife());
        *self.v_mut() = lambda * self.v() + (1.0 - lambda) * r2;
    }

    fn variance(&self) -> f64 {
        self.v
    }
}
