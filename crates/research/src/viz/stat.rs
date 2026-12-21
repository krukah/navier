//! Small numeric helpers shared by the figures: finite-aware range, percentile, index
//! down-sampling, and the OFI binned-mean. The OLS fit is reused from [`crate::Fit`].

use std::iter::StepBy;
use std::ops::Range;

use crate::num::{Real, Whole};

/// Summary statistics over a column of samples, skipping non-finite values.
pub(crate) trait Stat {
    /// The `(min, max)` of the finite values, or `(+∞, −∞)` when none are finite.
    fn range(&self) -> (f64, f64);
    /// The `p`-th percentile (0–100) of the finite values, nearest-rank; `0.0` when none.
    fn percentile(&self, p: f64) -> f64;
    /// Evenly-spaced indices into this column, about `target` of them — thins dense series for SVG.
    fn downsample(&self, target: usize) -> StepBy<Range<usize>>;
    /// Mean `ys` per bin of this column over `[lo, hi)` split into `nb` bins, keeping only bins
    /// with ≥3 points — the clean signal the OFI scatter draws through its quantized noise.
    fn binned_mean(&self, ys: &[f64], lo: f64, hi: f64, nb: usize) -> Vec<(f64, f64)>;
}

impl Stat for [f64] {
    fn range(&self) -> (f64, f64) {
        self.iter()
            .copied()
            .filter(|&v| v.is_finite())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)))
    }

    fn percentile(&self, p: f64) -> f64 {
        let mut v = self.iter().copied().filter(|&x| x.is_finite()).collect::<Vec<f64>>();
        if v.is_empty() {
            return 0.0;
        }
        v.sort_by(f64::total_cmp);
        v[(p / 100.0 * (v.len() - 1).real()).index().min(v.len() - 1)]
    }

    fn downsample(&self, target: usize) -> StepBy<Range<usize>> {
        let hi = self.len();
        (0..hi).step_by((hi / target.max(1)).max(1))
    }

    fn binned_mean(&self, ys: &[f64], lo: f64, hi: f64, nb: usize) -> Vec<(f64, f64)> {
        let mut acc = vec![(0.0f64, 0usize); nb];
        for (&x, &y) in self.iter().zip(ys) {
            if x.is_finite() && y.is_finite() && x >= lo && x < hi {
                let b = ((x - lo) / (hi - lo) * nb.real()).index().min(nb - 1);
                acc[b].0 += y;
                acc[b].1 += 1;
            }
        }
        (0..nb)
            .filter(|&b| acc[b].1 >= 3)
            .map(|b| (lo + (b.real() + 0.5) / nb.real() * (hi - lo), acc[b].0 / acc[b].1.real()))
            .collect()
    }
}
