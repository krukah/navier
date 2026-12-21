//! The fitted Stoikov microprice adjustment: `P_micro = M + g(I)`, not the weighted-mid tilt.
//! `research` fits `g` offline (forward mid-drift per imbalance bin, antisymmetrized) and it is
//! injected as a per-bin table; bins index `I ∈ [0,1]` exactly as the research sweep does, so
//! live and offline bucket identically. Uncalibrated instruments fall back to the weighted mid.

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
        (!self.g.is_empty()).then(|| self.g[self.bin(imbalance)])
    }

    /// `⌊I·B⌋` clamped to `[0, B−1]`; a NaN imbalance lands in bin 0.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "B is a small table length and the float→index floor is the binning rule"
    )]
    fn bin(&self, imbalance: f64) -> usize {
        ((imbalance * self.g.len() as f64) as usize).min(self.g.len() - 1)
    }

    /// The number of imbalance bins `B` the table resolves.
    pub fn bins(&self) -> usize {
        self.g.len()
    }
}
