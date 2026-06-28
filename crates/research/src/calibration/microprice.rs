//! Fit the Stoikov microprice adjustment `g(I)` (SIGNALS §2.3) from recorded signal outputs —
//! the calibration counterpart to [`microprice`](crate::microprice)'s validation report.
//!
//! The substrate anchors quotes on `P_micro = M + g(I,S)`; `g` is the conditional expectation of
//! forward mid-drift given book state, **not** the closed-form weighted-mid tilt. This stage bins
//! recorded `(imbalance → realized forward mid-drift)` over the lake at a short horizon and emits
//! the per-imbalance-bin table, antisymmetrized to `g(I) = −g(1−I)` (SIGNALS §2.3, the symmetry
//! constraint). First cut is imbalance-only — the `S` axis is a later extension behind the same
//! table. It reuses [`Series::sweep`] rather than reimplementing the binning, so the fit and the
//! validation report bucket identically (the parity contract, CONVENTIONS §5.8).
//!
//! The horizon is deliberately **short** ([`MICRO_HORIZON_SECS`]): long-horizon drift conflates
//! momentum (the OFI β edge) with the state-resetting microprice component, and would double-count
//! (SIGNALS §2.3 caveat). The forward grid is exactly the validation sweep's shortest horizon.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::microprice::N_BINS;
use crate::microprice::Series;
use crate::microprice::Sweep;

const NS_PER_SEC: f64 = 1_000_000_000.0;

/// The forward horizon (seconds) the `g(I)` drift is measured over — the short, state-resetting
/// window (SIGNALS §2.3 caveat), the shortest of the validation report's horizons.
pub const MICRO_HORIZON_SECS: f64 = 1.0;

/// Round to `dp` decimal places (presentation rounding for the JSON report).
fn round_to(x: f64, dp: i32) -> f64 {
    let f = 10f64.powi(dp);
    (x * f).round() / f
}

/// A fitted `g(I)` table for one asset: the antisymmetrized forward mid-drift per imbalance bin
/// (`None` where a bin or its reflection had no samples), plus the total sample count `n`. The
/// per-bin value is the substrate's microprice adjustment in price units.
#[derive(Clone, Debug, PartialEq)]
pub struct Micro {
    g: [Option<f64>; N_BINS],
    n: usize,
}

impl Micro {
    /// Fit from a forward sweep at the calibration horizon: per bin `b` with reflection
    /// `r = N−1−b`, the antisymmetric estimate `g[b] = ½(ΔM[b] − ΔM[r])` when **both** bins have
    /// samples, else `None`. Folding enforces `g(I) = −g(1−I)` and `g(½) = 0` exactly, halving the
    /// data requirement and guaranteeing an unbiased live anchor (SIGNALS §2.3).
    pub fn fit(sweep: &Sweep) -> Self {
        let drift = |b: usize| sweep.dm_mean(0, b);
        let g = std::array::from_fn(|b| {
            let r = N_BINS - 1 - b;
            match (drift(b), drift(r)) {
                (Some(x), Some(y)) => Some(0.5 * (x - y)),
                _ => None,
            }
        });
        let n = (0..N_BINS).map(|b| sweep.count(b) as usize).sum();
        Self { g, n }
    }

    /// The antisymmetrized adjustment per imbalance bin, low→high (`None` = no data).
    pub fn g(&self) -> &[Option<f64>; N_BINS] {
        &self.g
    }

    /// Total samples binned across the table.
    pub fn n(&self) -> usize {
        self.n
    }

    /// Whether every bin resolved — a complete table the loader can consume as a flat array.
    pub fn is_complete(&self) -> bool {
        self.g.iter().all(Option::is_some)
    }
}

/// Fit the `g(I)` table per asset over the loaded signal series, at [`MICRO_HORIZON_SECS`].
pub fn microprice(cols: &BTreeMap<String, Series>) -> BTreeMap<String, Micro> {
    let horizon_ns = (MICRO_HORIZON_SECS * NS_PER_SEC) as i64;
    cols.iter()
        .map(|(a, s)| (a.clone(), Micro::fit(&s.sweep(&[horizon_ns]))))
        .collect()
}

/// [`microprice`] as the JSON object the `calibrate` CLI emits under `microprice` — per asset the
/// `g` bin table (rounded, `null` for empty bins), `n`, and the horizon for provenance.
pub fn microprice_value(cols: &BTreeMap<String, Series>) -> Value {
    let assets: Map<String, Value> = microprice(cols)
        .into_iter()
        .map(|(a, m)| {
            let g: Vec<Value> = m
                .g()
                .iter()
                .map(|v| match v {
                    Some(x) => json!(round_to(*x, 6)),
                    None => Value::Null,
                })
                .collect();
            (a, json!({ "g": g, "n": m.n() }))
        })
        .collect();
    json!({
        "horizon_secs": MICRO_HORIZON_SECS,
        "bins": N_BINS,
        "assets": assets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: i64 = NS_PER_SEC as i64;

    /// Build a series of `(t 1s apart, mid, imbalance)` rows; `gsub` is unused by the fit.
    fn series(mid: &[f64], imb: &[f64]) -> Series {
        let cols = imb
            .iter()
            .enumerate()
            .map(|(k, _)| format!("{},0,{},{},{}", k as i64 * S, mid[k], imb[k], mid[k]))
            .collect::<Vec<_>>()
            .join("\n");
        let csv = format!("t_mono,asset,mid,imbalance,microprice\n{cols}\n");
        let dir = std::env::temp_dir().join(format!("micro_fit_{}", mid.len()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.csv");
        std::fs::write(&path, csv).unwrap();
        crate::microprice::load(&path).unwrap().remove("0").unwrap()
    }

    #[test]
    fn antisymmetric_drift_fits_folded_table() {
        // High-imbalance samples (bin 9) precede +1 moves, low (bin 0) precede −1: realized 1s ΔM
        // is +1 in bin 9, −1 in bin 0. Folding: g[9] = ½(1 − (−1)) = 1, g[0] = ½(−1 − 1) = −1;
        // the last row has no forward sample, the unpaired middle bins stay None.
        let mid = [0.0, 1.0, 2.0, 1.0, 0.0];
        let imb = [0.95, 0.95, 0.05, 0.05, 0.95];
        let m = Micro::fit(&series(&mid, &imb).sweep(&[S]));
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
        let m = Micro::fit(&series(&mid, &imb).sweep(&[S]));
        assert!(m.g().iter().all(Option::is_none));
        assert_eq!(m.n(), 4);
    }
}
