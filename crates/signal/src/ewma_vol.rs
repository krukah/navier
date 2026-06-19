//! Time-aware EWMA volatility — the default [`VolEstimator`] (SIGNALS §6.1, §10).

use crate::vol_estimator::VolEstimator;

/// An exponentially-weighted moving variance of log-returns with **time-aware** decay
/// (SIGNALS §6.1): `v ← λ·v + (1−λ)·r²`, `λ = 2^(−Δt/halflife)` — a true half-life (`λ = ½`
/// at `Δt = halflife`) that stays correct under the irregular spacing of event-sampled mids
/// (deterministic given the event stream, §9.1). Seeded from the first return so it does not
/// underweight early data. `halflife` (the horizon's, a prior) is in nanoseconds.
#[derive(Clone, Copy, Debug)]
pub struct EwmaVol {
    halflife: f64,
    v: f64,
    primed: bool,
}

impl EwmaVol {
    /// An estimator with the given `halflife` (nanoseconds).
    pub fn new(halflife: u64) -> Self {
        Self {
            halflife: halflife as f64,
            v: 0.0,
            primed: false,
        }
    }
}

impl VolEstimator for EwmaVol {
    fn update(&mut self, log_return: f64, dt: u64) {
        let r2 = log_return * log_return;
        if !self.primed {
            self.v = r2;
            self.primed = true;
            return;
        }
        let lambda = 2f64.powf(-(dt as f64) / self.halflife);
        self.v = lambda * self.v + (1.0 - lambda) * r2;
    }

    fn variance(&self) -> f64 {
        self.v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_return_seeds_the_variance() {
        let mut e = EwmaVol::new(10);
        e.update(0.02, 5);
        assert!((e.variance() - 0.0004).abs() <= 1e-12); // r² = 0.02²
    }

    #[test]
    fn half_life_halves_the_old_weight() {
        // dt == halflife ⇒ λ = ½: v = ½·r1² + ½·r2².
        let mut e = EwmaVol::new(10);
        e.update(0.02, 0); // seed v = 4e-4
        e.update(0.0, 10); // r2 = 0 ⇒ v = ½·4e-4 + ½·0 = 2e-4
        assert!((e.variance() - 0.0002).abs() <= 1e-12);
    }
}
