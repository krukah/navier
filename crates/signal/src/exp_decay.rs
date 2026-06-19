//! Exponential-decay depth weighting (SIGNALS §3, §10) — the default [`LevelWeights`].

use crate::level_weights::LevelWeights;

/// Exponential decay `w_ℓ = ρ^ℓ` (`ℓ` = rank from the touch), the default depth-weight family
/// (SIGNALS §10, prior `ρ = 0.5`). `ρ = 1` weights all levels equally; `ρ → 0` collapses to
/// best-level only. `ρ` is injected config, calibrated later.
#[derive(Clone, Copy, Debug)]
pub struct ExpDecay {
    rho: f64,
}

impl ExpDecay {
    /// Exponential decay with ratio `rho ∈ (0, 1]`.
    pub fn new(rho: f64) -> Self {
        Self { rho }
    }
}

impl LevelWeights for ExpDecay {
    fn weight(&self, rank: usize) -> f64 {
        self.rho.powi(rank as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_each_level_at_rho_one_half() {
        let w = ExpDecay::new(0.5);
        assert_eq!(w.weight(0), 1.0);
        assert_eq!(w.weight(1), 0.5);
        assert_eq!(w.weight(2), 0.25);
    }
}
