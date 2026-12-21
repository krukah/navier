//! Fit the Stoikov microprice adjustment `g(I)` (SIGNALS §2.3) from recorded signal outputs: bin
//! `(imbalance → forward mid-drift)` at a short horizon, antisymmetrized to `g(I) = −g(1−I)`.
//! Imbalance-only for now; it reuses [`Series::sweep`] so fit and validation bucket identically.
//! The horizon is short because long-horizon drift conflates OFI momentum with the
//! state-resetting microprice component and would double-count it.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::microprice::N_BINS;
use crate::microprice::Series;
use crate::microprice::Sweep;
use crate::num::{Round, Whole};

const NS_PER_SEC: f64 = 1_000_000_000.0;

/// The forward horizon (seconds) the `g(I)` drift is measured over — the short, state-resetting
/// window (SIGNALS §2.3 caveat), the shortest of the validation report's horizons.
pub const MICRO_HORIZON_SECS: f64 = 1.0;

/// A fitted `g(I)` table for one asset: the antisymmetrized forward mid-drift per imbalance bin
/// (`None` where a bin or its reflection had no samples), plus the total sample count `n`. The
/// per-bin value is the substrate's microprice adjustment in price units.
#[derive(Clone, Debug, PartialEq)]
pub struct Micro {
    g: [Option<f64>; N_BINS],
    n: u64,
}

impl Micro {
    /// Fit from a forward sweep at the calibration horizon: per bin `b` with reflection
    /// `r = N−1−b`, the antisymmetric estimate `g[b] = ½(ΔM[b] − ΔM[r])` when **both** bins have
    /// samples, else `None`. Folding enforces `g(I) = −g(1−I)` and `g(½) = 0` exactly, halving the
    /// data requirement and guaranteeing an unbiased live anchor (SIGNALS §2.3).
    #[must_use]
    pub fn fit(sweep: &Sweep) -> Self {
        let drift = |b: usize| sweep.dm_mean(0, b);
        let g = std::array::from_fn(|b| {
            let r = N_BINS - 1 - b;
            match (drift(b), drift(r)) {
                (Some(x), Some(y)) => Some(0.5 * (x - y)),
                _ => None,
            }
        });
        let n = (0..N_BINS).map(|b| sweep.count(b)).sum();
        Self { g, n }
    }

    /// The antisymmetrized adjustment per imbalance bin, low→high (`None` = no data).
    #[must_use]
    pub fn g(&self) -> &[Option<f64>; N_BINS] {
        &self.g
    }

    /// Total samples binned across the table.
    #[must_use]
    pub fn n(&self) -> u64 {
        self.n
    }

    /// Whether every bin resolved — a complete table the loader can consume as a flat array.
    pub fn is_complete(&self) -> bool {
        self.g().iter().all(Option::is_some)
    }

    /// Fit the `g(I)` table per asset over the loaded signal series, at [`MICRO_HORIZON_SECS`].
    #[must_use]
    pub fn per_asset(cols: &BTreeMap<String, Series>) -> BTreeMap<String, Self> {
        let horizon_ns = (MICRO_HORIZON_SECS * NS_PER_SEC).whole();
        cols.iter()
            .map(|(a, s)| (a.clone(), Self::fit(&s.sweep(&[horizon_ns]))))
            .collect()
    }

    /// [`Micro::per_asset`] as the JSON object the `calibrate` CLI emits under `microprice`: per
    /// asset the `g` bin table (rounded, `null` for empty bins), `n`, and the horizon.
    #[must_use]
    pub fn report(cols: &BTreeMap<String, Series>) -> Value {
        let assets = Self::per_asset(cols)
            .into_iter()
            .map(|(a, m)| {
                let g = m
                    .g()
                    .iter()
                    .map(|v| match v {
                        Some(x) => json!(x.round_to(6)),
                        None => Value::Null,
                    })
                    .collect::<Vec<Value>>();
                (a, json!({ "g": g, "n": m.n() }))
            })
            .collect::<Map<String, Value>>();
        json!({
            "horizon_secs": MICRO_HORIZON_SECS,
            "bins": N_BINS,
            "assets": assets,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = 1_000_000_000;

    impl Series {
        /// A series of `(t 1s apart, mid, imbalance)` rows; `gsub` is unused by the fit.
        fn synthetic(mid: &[f64], imb: &[f64]) -> Self {
            let cols = (0i64..)
                .zip(mid.iter().zip(imb))
                .map(|(k, (m, i))| format!("{},0,{m},{i},{m}", k * S))
                .collect::<Vec<_>>()
                .join("\n");
            let csv = format!("t_mono,asset,mid,imbalance,microprice\n{cols}\n");
            let dir = std::env::temp_dir().join(format!("micro_fit_{}", mid.len()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("s.csv");
            std::fs::write(&path, csv).unwrap();
            Series::load(&path).unwrap().remove("0").unwrap()
        }
    }

    #[test]
    fn antisymmetric_drift_fits_folded_table() {
        // Bin 9 precedes +1 moves and bin 0 precedes −1, so g[9] = ½(1 − (−1)) = 1 and g[0] = −1.
        // The last row has no forward sample; the unpaired middle bins stay None.
        let mid = [0.0, 1.0, 2.0, 1.0, 0.0];
        let imb = [0.95, 0.95, 0.05, 0.05, 0.95];
        let m = Micro::fit(&Series::synthetic(&mid, &imb).sweep(&[S]));
        assert_eq!(m.g()[N_BINS - 1], Some(1.0));
        assert_eq!(m.g()[0], Some(-1.0));
        assert_eq!(m.g()[5], None);
        assert!(!m.is_complete());
        assert_eq!(m.n(), 5);
    }

    #[test]
    fn empty_bins_yield_no_estimate() {
        // All imbalance pinned to the top bin ⇒ its reflection (bin 0) is empty ⇒ no fold.
        let mid = [100.0, 101.0, 102.0, 103.0];
        let imb = [0.95, 0.95, 0.95, 0.95];
        let m = Micro::fit(&Series::synthetic(&mid, &imb).sweep(&[S]));
        assert!(m.g().iter().all(Option::is_none));
        assert_eq!(m.n(), 4);
    }
}
