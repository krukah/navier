//! Small numeric helpers shared by the figures — finite-aware range, percentile, index
//! down-sampling, and the OFI binned-mean. Non-type helpers, so they live in a purpose-named
//! file (CONVENTIONS §10); the OLS fit is reused from [`crate::Fit`].

/// The `(min, max)` of the finite values, or `(+∞, −∞)` when none are finite.
pub(crate) fn range(xs: &[f64]) -> (f64, f64) {
    xs.iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}

/// The `p`-th percentile (0–100) of the finite values, nearest-rank; `0.0` when none.
pub(crate) fn percentile(xs: &[f64], p: f64) -> f64 {
    let mut v: Vec<f64> = xs.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[((p / 100.0 * (v.len() - 1) as f64) as usize).min(v.len() - 1)]
}

/// Evenly-spaced indices over `0..hi`, about `target` of them — thins dense series for SVG.
pub(crate) fn downsample(hi: usize, target: usize) -> impl Iterator<Item = usize> {
    (0..hi).step_by((hi / target.max(1)).max(1))
}

/// Mean `y` per `x`-bin over `[lo, hi)` split into `nb` bins, keeping only bins with ≥3 points —
/// the clean signal the OFI scatter draws through its quantized noise.
pub(crate) fn binned_mean(xs: &[f64], ys: &[f64], lo: f64, hi: f64, nb: usize) -> Vec<(f64, f64)> {
    let mut acc = vec![(0.0f64, 0usize); nb];
    for (&x, &y) in xs.iter().zip(ys) {
        if x.is_finite() && y.is_finite() && x >= lo && x < hi {
            let b = (((x - lo) / (hi - lo) * nb as f64) as usize).min(nb - 1);
            acc[b].0 += y;
            acc[b].1 += 1;
        }
    }
    (0..nb)
        .filter(|&b| acc[b].1 >= 3)
        .map(|b| {
            (
                lo + (b as f64 + 0.5) / nb as f64 * (hi - lo),
                acc[b].0 / acc[b].1 as f64,
            )
        })
        .collect()
}
