//! An ordinary-least-squares fit `y = β·x + α` with R² — the per-asset output of the OFI
//! price-impact regression (calibrate.py `_ols`).

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::calibration::Sample;
use crate::num::{Real, Round, Whole};

const NS_PER_SEC: f64 = 1_000_000_000.0;

/// The SIGNALS §10 OFI rolling window in seconds — also the price-impact regression interval.
pub const OFI_WINDOW_SECS: f64 = 10.0;

/// An OLS result. `beta`/`intercept`/`r2` are `None` for a degenerate fit (fewer than 3
/// points, or no variance in x or y); `n` is the sample count regardless. `r2` is stored raw —
/// callers round at the presentation edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    beta: Option<f64>,
    intercept: Option<f64>,
    r2: Option<f64>,
    n: usize,
}

impl Fit {
    /// Fit `ys = β·xs + α` by OLS. Degenerate when `n < 3` or x/y has no variance.
    #[must_use]
    pub fn ols(xs: &[f64], ys: &[f64]) -> Self {
        let n = xs.len();
        if n < 3 {
            return Self::degenerate(n);
        }
        let mx = xs.iter().sum::<f64>() / n.real();
        let my = ys.iter().sum::<f64>() / n.real();
        let sxx = xs.iter().map(|x| (x - mx).powi(2)).sum::<f64>();
        let syy = ys.iter().map(|y| (y - my).powi(2)).sum::<f64>();
        let sxy = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>();
        if sxx == 0.0 || syy == 0.0 {
            return Self::degenerate(n);
        }
        let beta = sxy / sxx;
        Self {
            beta: Some(beta),
            intercept: Some(my - beta * mx),
            r2: Some(sxy * sxy / (sxx * syy)),
            n,
        }
    }

    /// A fit with no estimate (too few points, or no variance) — only the count survives.
    #[must_use]
    pub fn degenerate(n: usize) -> Self {
        Self {
            beta: None,
            intercept: None,
            r2: None,
            n,
        }
    }

    /// The Cont-Kukanov-Stoikov price-impact slope `β` (§4.4) per asset. Samples `(mid, OFI)` on a
    /// non-overlapping grid one window apart (independent samples), then regresses
    /// `Δmid = β·OFI + α`. Only grid samples are kept, so an archive CSV fits in memory.
    #[must_use]
    pub fn ofi_impact(samples: &[Sample], window_secs: f64) -> BTreeMap<String, Self> {
        let window_ns = (window_secs * NS_PER_SEC).whole();
        let mut grid: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
        let mut next_t: BTreeMap<String, i64> = BTreeMap::new();
        for s in samples {
            let (Some(mid), Some(ofi)) = (s.mid(), s.ofi()) else {
                continue;
            };
            if next_t.get(s.asset()).is_none_or(|nt| s.t_mono() >= *nt) {
                grid.entry(s.asset().to_string()).or_default().push((mid, ofi));
                next_t.insert(s.asset().to_string(), s.t_mono() + window_ns);
            }
        }
        grid.into_iter()
            .map(|(a, pts)| {
                let xs = pts.iter().skip(1).map(|p| p.1).collect::<Vec<f64>>();
                let ys = pts.windows(2).map(|w| w[1].0 - w[0].0).collect::<Vec<f64>>();
                (a, Self::ols(&xs, &ys))
            })
            .collect()
    }

    /// [`Fit::ofi_impact`] as the JSON object `calibrate.py` emits under `ofi_impact` (R² rounded to 4).
    #[must_use]
    pub fn ofi_impact_value(samples: &[Sample], window_secs: f64) -> Value {
        let fits = Self::ofi_impact(samples, window_secs)
            .into_iter()
            .map(|(a, f)| {
                let v = json!({
                    "beta": f.beta(),
                    "intercept": f.intercept(),
                    "r2": f.r2().map(|r| r.round_to(4)),
                    "n": f.n(),
                });
                (a, v)
            })
            .collect::<Map<String, Value>>();
        Value::Object(fits)
    }

    /// The slope `β` (price move per unit net flow), or `None` when degenerate.
    #[must_use]
    pub fn beta(&self) -> Option<f64> {
        self.beta
    }

    /// The intercept `α`, or `None` when degenerate.
    #[must_use]
    pub fn intercept(&self) -> Option<f64> {
        self.intercept
    }

    /// The coefficient of determination `R²`, raw and unrounded, or `None` when degenerate.
    #[must_use]
    pub fn r2(&self) -> Option<f64> {
        self.r2
    }

    /// The sample count `n` — present even for a degenerate fit.
    #[must_use]
    pub fn n(&self) -> usize {
        self.n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_line_fits_perfectly() {
        let xs = [1.0, 2.0, 3.0, 4.0];
        let ys: Vec<f64> = xs.iter().map(|x| 2.0 * x + 5.0).collect();
        let fit = Fit::ols(&xs, &ys);
        assert_eq!(fit.n(), 4);
        assert!((fit.beta().unwrap() - 2.0).abs() < 1e-9);
        assert!((fit.intercept().unwrap() - 5.0).abs() < 1e-9);
        assert!((fit.r2().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn too_few_points_is_degenerate() {
        let fit = Fit::ols(&[1.0, 2.0], &[1.0, 2.0]);
        assert_eq!(fit, Fit::degenerate(2));
    }

    #[test]
    fn flat_x_is_degenerate() {
        let fit = Fit::ols(&[3.0, 3.0, 3.0, 3.0], &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(fit.beta(), None);
        assert_eq!(fit.n(), 4);
    }

    #[test]
    fn ofi_impact_is_exact_on_synthetic_line() {
        // Δmid ≡ 2·OFI, rows spaced >1 window apart ⇒ β=2, α=0, R²=1, n=4 (5 samples − seed).
        let step: i64 = 11_000_000_000;
        let ofis = [0.0, 3.0, -1.0, 5.0, 2.0];
        let mut mids = vec![100.0];
        for o in &ofis[1..] {
            mids.push(mids.last().copied().unwrap_or(0.0) + 2.0 * o);
        }
        let samples: Vec<Sample> = (0i64..)
            .zip(mids.iter().zip(&ofis))
            .map(|(k, (&mid, &ofi))| Sample::new("0".into(), k * step, Some(mid), Some(ofi)))
            .collect();
        let fit = Fit::ofi_impact(&samples, OFI_WINDOW_SECS)["0"];
        assert_eq!(fit.n(), 4);
        assert!((fit.beta().unwrap() - 2.0).abs() < 1e-9);
        assert!(fit.intercept().unwrap().abs() < 1e-9);
        assert!((fit.r2().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn ofi_impact_over_recorded_signals_is_degenerate() {
        // The 3 ms reference session yields one grid sample ⇒ n < 3 ⇒ no estimate.
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
        let samples = Sample::read(format!("{fixtures}/reference.signals.csv")).unwrap();
        let mut assets: Vec<&str> = samples.iter().map(Sample::asset).collect();
        assets.sort_unstable();
        assets.dedup();
        assert_eq!(assets, ["0"]);
        let fit = Fit::ofi_impact(&samples, OFI_WINDOW_SECS)["0"];
        assert!(fit.n() < 3 && fit.beta().is_none());
    }
}
