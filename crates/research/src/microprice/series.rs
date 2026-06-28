use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

use super::sweep::*;

const NS_PER_SEC: i64 = 1_000_000_000;
const HORIZONS_S: [i64; 3] = [1, 10, 60]; // forward windows to watch ΔM converge toward g_sub
/// Imbalance bins over `[0, 1]` — the shared resolution of the forward-drift sweep and the
/// calibration `g(I)` table.
pub const N_BINS: usize = 10;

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

/// Per-asset columns from a `navier signals` / `archive` CSV. Rows missing mid,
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
    /// Forward-drift sweep of this series at `horizons_ns` (reuses [`sweep`]) — the shared
    /// binning the calibration `g(I)` fit and this validation report both read, so the offline
    /// table and the validation bucket identically (CONVENTIONS §5.8).
    pub fn sweep(&self, horizons_ns: &[i64]) -> Sweep {
        sweep(&self.t, &self.mid, &self.imb, &self.gsub, horizons_ns)
    }

    fn new() -> Self {
        Self {
            t: vec![],
            mid: vec![],
            imb: vec![],
            gsub: vec![],
        }
    }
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
