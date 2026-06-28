//! The fitted Stoikov microprice adjustment `g(I,S)` (SIGNALS §2.3).
//!
//! `P_micro = M + g(I,S)` is the imbalance/spread-conditioned martingale fair value — **not**
//! the closed-form weighted-mid tilt `(I−½)·S`. `g` is data-estimated offline (the `research`
//! crate fits the realized short-horizon forward mid-drift per imbalance bin, antisymmetrized to
//! `g(I) = −g(1−I)`) and injected here as a small per-bin lookup table. Until a table is
//! calibrated for an instrument the substrate falls back to the documented weighted-mid stand-in
//! (SIGNALS §2.3, the degraded-book contract §9.1).
//!
//! First cut is imbalance-only (`S` folded out): the bins index best-level imbalance `I ∈ [0,1]`
//! exactly as the research validation sweep does, so the live lookup and the offline fit bucket
//! identically — the parity contract (CONVENTIONS §5.8). A spread axis is a later research
//! extension behind this same type.

/// A fitted `g(I)` table: the microprice adjustment (in price units) per imbalance bin, ordered
/// low→high imbalance. Cloned into [`SubstrateConfig`](crate::SubstrateConfig) once at startup,
/// never rebuilt on the hot path; the per-tick lookup is a single bounded index, alloc-free.
#[derive(Clone, Debug, PartialEq)]
pub struct Micro {
    g: Vec<f64>,
}

impl Micro {
    /// A table from the per-bin adjustments (low→high imbalance). An empty table yields no
    /// adjustment, so consumers fall back to the weighted-mid stand-in.
    pub fn new(g: Vec<f64>) -> Self {
        Self { g }
    }

    /// The fitted adjustment `g(I)` for imbalance `I`, or `None` when the table is empty (no
    /// calibration ⇒ weighted-mid fallback). Binning mirrors the research sweep:
    /// `bin = ⌊I·B⌋` clamped to `B−1`.
    pub fn adjust(&self, imbalance: f64) -> Option<f64> {
        (!self.g.is_empty()).then(|| {
            let b = ((imbalance * self.g.len() as f64) as usize).min(self.g.len() - 1);
            self.g[b]
        })
    }

    /// The number of imbalance bins `B` the table resolves.
    pub fn bins(&self) -> usize {
        self.g.len()
    }
}
