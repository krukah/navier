use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::sweep::*;
use crate::ResearchError;
use crate::data::{SignalColumn, SignalCsv};
use crate::num::{Real, Round};

const NS_PER_SEC: i64 = 1_000_000_000;
const HORIZONS_S: [i64; 3] = [1, 10, 60]; // forward windows to watch ΔM converge toward g_sub
/// Imbalance bins over `[0, 1]` — the shared resolution of the forward-drift sweep and the
/// calibration `g(I)` table.
pub const N_BINS: usize = 10;

/// One asset's compact forward-drift columns: monotonic time (ns), mid, imbalance, and
/// `g_sub = microprice − mid` (the substrate's current adjustment).
pub struct Series {
    t: Vec<i64>,
    mid: Vec<f64>,
    imb: Vec<f64>,
    gsub: Vec<f64>,
}

impl Series {
    /// Per-asset columns from a `navier signals` / `archive` CSV. Rows missing mid,
    /// imbalance, or microprice are skipped.
    pub fn load(path: impl AsRef<Path>) -> Result<BTreeMap<String, Self>, ResearchError> {
        let mut csv = SignalCsv::open(path.as_ref())?;
        let (ti, ai, mi, ii, pi) = (
            csv.column(SignalColumn::TMono)?,
            csv.column(SignalColumn::Asset)?,
            csv.column(SignalColumn::Mid)?,
            csv.column(SignalColumn::Imbalance)?,
            csv.column(SignalColumn::Microprice)?,
        );
        let mut cols: BTreeMap<String, Self> = BTreeMap::new();
        for rec in csv.records() {
            let rec = rec?;
            let (Some(mid), Some(imb), Some(micro)) =
                (Self::cell(rec.get(mi)), Self::cell(rec.get(ii)), Self::cell(rec.get(pi)))
            else {
                continue;
            };
            let s = cols
                .entry(rec.get(ai).unwrap_or_default().to_string())
                .or_insert_with(Self::new);
            s.t_mut().push(rec.get(ti).unwrap_or_default().parse().unwrap_or(0));
            s.mid_mut().push(mid);
            s.imb_mut().push(imb);
            s.gsub_mut().push(micro - mid);
        }
        Ok(cols)
    }

    /// A non-empty signal cell as a float (`None` for empty or unparseable).
    fn cell(s: Option<&str>) -> Option<f64> {
        s.filter(|c| !c.is_empty()).and_then(|c| c.parse().ok())
    }

    /// Forward-drift sweep of this series at `horizons_ns`: the shared binning the calibration
    /// `g(I)` fit and this validation report both read, so the two bucket identically.
    #[must_use]
    pub fn sweep(&self, horizons_ns: &[i64]) -> Sweep {
        Sweep::new(self.t(), self.mid(), self.imb(), self.gsub(), horizons_ns)
    }

    fn new() -> Self {
        Self {
            t: vec![],
            mid: vec![],
            imb: vec![],
            gsub: vec![],
        }
    }

    /// Pearson correlation of two equal-length series, or `None` for fewer than 3 points or no
    /// variance (matching `statistics.correlation`'s domain).
    fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
        if xs.len() < 3 {
            return None;
        }
        let mx = xs.iter().sum::<f64>() / xs.len().real();
        let my = ys.iter().sum::<f64>() / ys.len().real();
        let sxx = xs.iter().map(|x| (x - mx).powi(2)).sum::<f64>();
        let syy = ys.iter().map(|y| (y - my).powi(2)).sum::<f64>();
        let sxy = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>();
        (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx * syy).sqrt())
    }

    /// Per-asset forward-drift report: each imbalance bin's mean `g_sub` + mean `ΔM` per horizon,
    /// plus the shape correlation and the scale ratio of `ΔM(long)` against `g_sub`.
    #[must_use]
    pub fn report(cols: &BTreeMap<String, Self>) -> Value {
        let horizons_ns = HORIZONS_S.iter().map(|s| s * NS_PER_SEC).collect::<Vec<i64>>();
        let last = horizons_ns.len() - 1;
        let out = cols
            .iter()
            .map(|(asset, s)| {
                let fit = s.sweep(&horizons_ns);
                let bins = (0..N_BINS)
                    .map(|b| {
                        let dm = (0..horizons_ns.len())
                            .map(|h| fit.dm_mean(h, b))
                            .collect::<Vec<Option<f64>>>();
                        json!({
                            "imbalance": ((b.real() + 0.5) / N_BINS.real()).round_to(3),
                            "g_sub": fit.g_sub_mean(b),
                            "dM": dm,
                            "n": fit.count(b),
                        })
                    })
                    .collect::<Vec<Value>>();
                let (mut gsv, mut dlv) = (Vec::new(), Vec::new());
                for b in 0..N_BINS {
                    if let (Some(g), Some(d)) = (fit.g_sub_mean(b), fit.dm_mean(last, b)) {
                        gsv.push(g);
                        dlv.push(d);
                    }
                }
                let ratios = gsv
                    .iter()
                    .zip(&dlv)
                    .filter(|(g, _)| g.abs() > 1e-9)
                    .map(|(g, d)| d / g)
                    .collect::<Vec<f64>>();
                let scale =
                    (!ratios.is_empty()).then(|| (ratios.iter().sum::<f64>() / ratios.len().real()).round_to(3));
                let v = json!({
                    "bins": bins,
                    "shape_corr_gsub_vs_dM_long": Self::pearson(&gsv, &dlv).map(|c| c.round_to(4)),
                    "scale_ratio_dM_long_over_gsub": scale,
                });
                (asset.clone(), v)
            })
            .collect::<Map<String, Value>>();
        Value::Object(out)
    }

    const fn gsub(&self) -> &[f64] {
        self.gsub.as_slice()
    }

    const fn imb(&self) -> &[f64] {
        self.imb.as_slice()
    }

    const fn mid(&self) -> &[f64] {
        self.mid.as_slice()
    }

    const fn t(&self) -> &[i64] {
        self.t.as_slice()
    }

    fn t_mut(&mut self) -> &mut Vec<i64> {
        &mut self.t
    }

    fn mid_mut(&mut self) -> &mut Vec<f64> {
        &mut self.mid
    }

    fn imb_mut(&mut self) -> &mut Vec<f64> {
        &mut self.imb
    }

    fn gsub_mut(&mut self) -> &mut Vec<f64> {
        &mut self.gsub
    }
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
        let fit = Sweep::new(&t, &mid, &imb, &gsub, &[s]);
        let top = N_BINS - 1;
        assert!((fit.g_sub_mean(top).unwrap() - 0.5).abs() < 1e-9);
        assert!((fit.dm_mean(0, top).unwrap() - 1.0).abs() < 1e-9); // forward 1s drift is +1.0
        assert_eq!(fit.count(0), 0); // empty low bins
        assert_eq!(fit.count(top), 4);
    }
}
