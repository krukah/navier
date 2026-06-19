//! Port of `research/microprice.py` — validate the substrate's microprice adjustment against
//! realized forward mid drift (SIGNALS §2.3).
//!
//! The substrate anchors quotes on the microprice `= mid + g(I,S)`; today the weighted-mid
//! adjustment `g_wmid = (I−0.5)·S`, i.e. exactly `microprice − mid` in a recorded signal CSV.
//! The micro-price (Stoikov 2017) is `lim_{τ→∞} E[mid_{t+τ} − mid_t | state]`, so the question
//! is empirical: does realized forward drift `ΔM` converge to our adjustment `g_sub`, per
//! imbalance bin and horizon? `ΔM(long) ≈ g_sub`, monotonic in imbalance ⇒ well-calibrated;
//! `ΔM` below `g_sub` ⇒ weighted-mid overshoots and the data wants a fitted `g`-table.
//!
//! Namespaced (`research::microprice`) because its [`load`] would collide with the journal
//! [`load`](crate::load) at the crate root.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

const NS_PER_SEC: i64 = 1_000_000_000;
const HORIZONS_S: [i64; 3] = [1, 10, 60]; // forward windows to watch ΔM converge toward g_sub
const N_BINS: usize = 10; // imbalance bins over [0, 1]

/// Round to `dp` decimal places (presentation rounding for the JSON report).
fn round_to(x: f64, dp: i32) -> f64 {
    let f = 10f64.powi(dp);
    (x * f).round() / f
}

/// One asset's compact forward-drift columns: monotonic time (ns), mid, imbalance, and
/// `g_sub = microprice − mid` (the substrate's current adjustment).
pub struct Series {
    t: Vec<i64>,
    mid: Vec<f64>,
    imb: Vec<f64>,
    gsub: Vec<f64>,
}

/// Per-asset columns from a `navier signals` / `archive-signals` CSV. Rows missing mid,
/// imbalance, or microprice are skipped.
pub fn load(path: impl AsRef<Path>) -> Result<BTreeMap<String, Series>> {
    let path = path.as_ref();
    let mut rdr =
        csv::Reader::from_path(path).with_context(|| format!("open {}", path.display()))?;
    let head = rdr.headers()?.clone();
    let at = |name: &str| {
        head.iter()
            .position(|h| h == name)
            .with_context(|| format!("signal CSV missing `{name}` column"))
    };
    let (ti, ai, mi, ii, pi) = (
        at("t_mono")?,
        at("asset")?,
        at("mid")?,
        at("imbalance")?,
        at("microprice")?,
    );
    let mut cols: BTreeMap<String, Series> = BTreeMap::new();
    for rec in rdr.records() {
        let rec = rec?;
        let (Some(mid), Some(imb), Some(micro)) =
            (cell(rec.get(mi)), cell(rec.get(ii)), cell(rec.get(pi)))
        else {
            continue;
        };
        let s = cols
            .entry(rec.get(ai).unwrap_or_default().to_string())
            .or_insert_with(Series::new);
        s.t.push(rec.get(ti).unwrap_or_default().parse().unwrap_or(0));
        s.mid.push(mid);
        s.imb.push(imb);
        s.gsub.push(micro - mid);
    }
    Ok(cols)
}

/// A non-empty signal cell as a float (`None` for empty or unparseable).
fn cell(s: Option<&str>) -> Option<f64> {
    s.filter(|c| !c.is_empty()).and_then(|c| c.parse().ok())
}

impl Series {
    fn new() -> Self {
        Self {
            t: vec![],
            mid: vec![],
            imb: vec![],
            gsub: vec![],
        }
    }
}

/// A per-imbalance-bin forward sweep: summed `g_sub` and summed realized `ΔM` (with counts) at
/// each horizon. The output of [`sweep`].
pub struct Sweep {
    gs: [(f64, u64); N_BINS],
    dm: Vec<[(f64, u64); N_BINS]>,
}

impl Sweep {
    /// Mean `g_sub` in `bin`, or `None` if the bin is empty.
    pub fn g_sub_mean(&self, bin: usize) -> Option<f64> {
        mean(self.gs[bin])
    }

    /// Mean realized `ΔM` in `bin` at horizon index `h`, or `None` if empty.
    pub fn dm_mean(&self, h: usize, bin: usize) -> Option<f64> {
        mean(self.dm[h][bin])
    }

    /// Sample count in `bin`.
    pub fn count(&self, bin: usize) -> u64 {
        self.gs[bin].1
    }
}

/// Mean of a `(sum, count)` accumulator, or `None` when empty.
fn mean((sum, n): (f64, u64)) -> Option<f64> {
    (n > 0).then(|| sum / n as f64)
}

/// One forward sweep over a series: per imbalance bin, accumulate `g_sub` and the realized
/// forward `ΔM = mid[j] − mid[i]` at each horizon, where `j` is the first index at least the
/// horizon ahead of `i`. Forward pointers are non-decreasing in `i` (single pass per horizon).
pub fn sweep(t: &[i64], mid: &[f64], imb: &[f64], gsub: &[f64], horizons_ns: &[i64]) -> Sweep {
    let n = t.len();
    let mut gs = [(0.0, 0u64); N_BINS];
    let mut dm = vec![[(0.0, 0u64); N_BINS]; horizons_ns.len()];
    let mut js = vec![0usize; horizons_ns.len()];
    for i in 0..n {
        let b = ((imb[i] * N_BINS as f64) as usize).min(N_BINS - 1);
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
    Sweep { gs, dm }
}

/// Pearson correlation of two equal-length series, or `None` for fewer than 3 points or no
/// variance (matching `statistics.correlation`'s domain).
fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    if xs.len() < 3 {
        return None;
    }
    let mx = xs.iter().sum::<f64>() / xs.len() as f64;
    let my = ys.iter().sum::<f64>() / ys.len() as f64;
    let sxx = xs.iter().map(|x| (x - mx).powi(2)).sum::<f64>();
    let syy = ys.iter().map(|y| (y - my).powi(2)).sum::<f64>();
    let sxy = xs
        .iter()
        .zip(ys)
        .map(|(x, y)| (x - mx) * (y - my))
        .sum::<f64>();
    (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx * syy).sqrt())
}

/// Per-asset forward-drift report: each imbalance bin's mean `g_sub` + mean `ΔM` per horizon,
/// plus the shape correlation and the scale ratio of `ΔM(long)` against `g_sub`.
pub fn report(cols: &BTreeMap<String, Series>) -> Value {
    let horizons_ns: Vec<i64> = HORIZONS_S.iter().map(|s| s * NS_PER_SEC).collect();
    let last = horizons_ns.len() - 1;
    let out: Map<String, Value> = cols
        .iter()
        .map(|(asset, s)| {
            let fit = sweep(&s.t, &s.mid, &s.imb, &s.gsub, &horizons_ns);
            let bins: Vec<Value> = (0..N_BINS)
                .map(|b| {
                    let dm: Vec<Option<f64>> =
                        (0..horizons_ns.len()).map(|h| fit.dm_mean(h, b)).collect();
                    json!({
                        "imbalance": round_to((b as f64 + 0.5) / N_BINS as f64, 3),
                        "g_sub": fit.g_sub_mean(b),
                        "dM": dm,
                        "n": fit.count(b),
                    })
                })
                .collect();
            let (mut gsv, mut dlv) = (Vec::new(), Vec::new());
            for b in 0..N_BINS {
                if let (Some(g), Some(d)) = (fit.g_sub_mean(b), fit.dm_mean(last, b)) {
                    gsv.push(g);
                    dlv.push(d);
                }
            }
            let ratios: Vec<f64> = gsv
                .iter()
                .zip(&dlv)
                .filter(|(g, _)| g.abs() > 1e-9)
                .map(|(g, d)| d / g)
                .collect();
            let scale = (!ratios.is_empty())
                .then(|| round_to(ratios.iter().sum::<f64>() / ratios.len() as f64, 3));
            let v = json!({
                "bins": bins,
                "shape_corr_gsub_vs_dM_long": pearson(&gsv, &dlv).map(|c| round_to(c, 4)),
                "scale_ratio_dM_long_over_gsub": scale,
            });
            (asset.clone(), v)
        })
        .collect();
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_drift_sweep_buckets_and_means() {
        // Four ticks 1s apart; mid rises $1/s; imbalance pinned at 0.95 (top bin); g_sub = 0.5.
        let s = NS_PER_SEC;
        let t = [0, s, 2 * s, 3 * s];
        let mid = [100.0, 101.0, 102.0, 103.0];
        let imb = [0.95, 0.95, 0.95, 0.95];
        let gsub = [0.5, 0.5, 0.5, 0.5];
        let fit = sweep(&t, &mid, &imb, &gsub, &[s]);
        let top = N_BINS - 1;
        assert!((fit.g_sub_mean(top).unwrap() - 0.5).abs() < 1e-9);
        assert!((fit.dm_mean(0, top).unwrap() - 1.0).abs() < 1e-9); // forward 1s drift is +1.0
        assert_eq!(fit.count(0), 0); // empty low bins
        assert_eq!(fit.count(top), 4);
    }
}
