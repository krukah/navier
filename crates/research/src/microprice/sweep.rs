use super::series::N_BINS;
use crate::num::{Real, Whole};

/// A per-imbalance-bin forward sweep: summed `g_sub` and summed realized `ΔM` (with counts) at
/// each horizon.
pub struct Sweep {
    gs: [(f64, u64); N_BINS],
    dm: Vec<[(f64, u64); N_BINS]>,
}

impl Sweep {
    /// One forward sweep over a series: per imbalance bin, accumulate `g_sub` and the realized
    /// `ΔM = mid[j] − mid[i]` at each horizon, `j` the first index at least the horizon ahead of
    /// `i`. Forward pointers are non-decreasing in `i` (single pass per horizon).
    #[must_use]
    pub fn new(t: &[i64], mid: &[f64], imb: &[f64], gsub: &[f64], horizons_ns: &[i64]) -> Self {
        let n = t.len();
        let mut gs = [(0.0, 0u64); N_BINS];
        let mut dm = vec![[(0.0, 0u64); N_BINS]; horizons_ns.len()];
        let mut js = vec![0usize; horizons_ns.len()];
        for i in 0..n {
            let b = (imb[i] * N_BINS.real()).index().min(N_BINS - 1);
            gs[b].0 += gsub[i];
            gs[b].1 += 1;
            for (h, &hz) in horizons_ns.iter().enumerate() {
                let mut j = js[h].max(i);
                while j < n && t[j] - t[i] < hz {
                    j += 1;
                }
                js[h] = j;
                if j < n {
                    dm[h][b].0 += mid[j] - mid[i];
                    dm[h][b].1 += 1;
                }
            }
        }
        Self { gs, dm }
    }

    /// Mean `g_sub` in `bin`, or `None` if the bin is empty.
    #[must_use]
    pub fn g_sub_mean(&self, bin: usize) -> Option<f64> {
        Self::mean(self.gs()[bin])
    }

    /// Mean realized `ΔM` in `bin` at horizon index `h`, or `None` if empty.
    #[must_use]
    pub fn dm_mean(&self, h: usize, bin: usize) -> Option<f64> {
        Self::mean(self.dm()[h][bin])
    }

    /// Sample count in `bin`.
    #[must_use]
    pub fn count(&self, bin: usize) -> u64 {
        self.gs()[bin].1
    }

    /// Mean of a `(sum, count)` accumulator, or `None` when empty.
    fn mean((sum, n): (f64, u64)) -> Option<f64> {
        (n > 0).then(|| sum / n.real())
    }

    const fn dm(&self) -> &[[(f64, u64); N_BINS]] {
        self.dm.as_slice()
    }

    const fn gs(&self) -> [(f64, u64); N_BINS] {
        self.gs
    }
}
