//! Exponential-decay depth weighting — the default [`LevelWeights`].

use crate::stats::LevelWeights;

/// Exponential decay `w_ℓ = ρ^ℓ` (`ℓ` = rank from the touch), the default depth-weight family
/// (prior `ρ = 0.5`). `ρ = 1` weights all levels equally; `ρ → 0` collapses to
/// best-level only. `ρ` is injected config, calibrated later.
#[derive(Clone, Copy, Debug)]
pub struct ExpDecay {
    rho: f64,
}

impl ExpDecay {
    /// Exponential decay with ratio `rho ∈ (0, 1]`.
    #[must_use]
    pub fn new(rho: f64) -> Self {
        Self { rho }
    }

    const fn rho(self) -> f64 {
        self.rho
    }
}

impl LevelWeights for ExpDecay {
    fn weight(&self, rank: usize) -> f64 {
        self.rho().powi(rank as i32)
    }
}
