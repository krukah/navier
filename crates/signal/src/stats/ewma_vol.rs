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
    pub fn new(halflife: u64) -> Self {
        Self {
            halflife: Self::nanos(halflife),
            v: 0.0,
            primed: false,
        }
    }

    #[allow(clippy::cast_precision_loss, reason = "nanosecond spans stay exact below 2^53 ns (~104 days)")]
    fn nanos(n: u64) -> f64 {
        n as f64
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
        let lambda = 2f64.powf(-Self::nanos(dt) / self.halflife);
        self.v = lambda * self.v + (1.0 - lambda) * r2;
    }

    fn variance(&self) -> f64 {
        self.v
    }
}
