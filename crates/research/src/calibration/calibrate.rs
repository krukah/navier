//! Port of `research/calibrate.py` — fit the SIGNALS §10 priors from a recorded session.
//!
//! Two input tiers, identical to the Python: the journal alone yields the VPIN volume-bucket
//! `V` (ELO convention) plus volatility / spread summary stats that sanity-check the σ and
//! microprice priors; a `navier signals` CSV adds the OFI→Δmid price-impact slope `β`/R² (§4.4)
//! via [`ofi_impact`]. Reading Rust's recorded OFI rather than recomputing it is the parity
//! contract — research never forks the hot-path accumulators.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

use crate::calibration::Fit;
use crate::calibration::Sample;
use crate::data::Record;

const BUCKETS_PER_DAY: f64 = 50.0; // ELO VPIN convention: bucket V = avg daily volume / 50
const SECONDS_PER_DAY: f64 = 86_400.0;
const NS_PER_SEC: f64 = 1_000_000_000.0;

/// The SIGNALS §10 OFI rolling window in seconds — also the price-impact regression interval.
pub const OFI_WINDOW_SECS: f64 = 10.0;

const NOTE: &str = "vpin_bucket_usd replaces SubstrateConfig.vpin_bucket; n=50, σ_ΔP window=n. \
OFI β (§4.4) and microprice g(I,S) (§2.3) are appended from the signals CSV when one is given.";

/// Round to `dp` decimal places (the JSON report's presentation rounding).
fn round_to(x: f64, dp: i32) -> f64 {
    let f = 10f64.powi(dp);
    (x * f).round() / f
}

/// Wall-clock span of the session in seconds (the only cross-record absolute clock).
fn span_seconds(recs: &[&Record]) -> f64 {
    if recs.len() < 2 {
        return 0.0;
    }
    let walls: Vec<u64> = recs.iter().map(|r| r.wall_ms()).collect();
    let lo = walls.iter().copied().min().unwrap_or(0);
    let hi = walls.iter().copied().max().unwrap_or(0);
    hi.saturating_sub(lo) as f64 / 1000.0
}

/// Time-ordered mid prices from BBO + snapshot records (records are already in event order).
fn mid_series(recs: &[&Record]) -> Vec<f64> {
    let mut mids = Vec::new();
    for r in recs.iter().copied() {
        match r {
            Record::Bbo(b) => {
                if let (Some(bid), Some(ask)) = (b.bid(), b.ask()) {
                    mids.push((bid.price().as_f64() + ask.price().as_f64()) / 2.0);
                }
            }
            Record::Snapshot(s) if !s.bids().is_empty() && !s.asks().is_empty() => {
                let bid = s
                    .bids()
                    .iter()
                    .map(|l| l.price().as_f64())
                    .fold(f64::MIN, f64::max);
                let ask = s
                    .asks()
                    .iter()
                    .map(|l| l.price().as_f64())
                    .fold(f64::MAX, f64::min);
                mids.push((bid + ask) / 2.0);
            }
            _ => {}
        }
    }
    mids
}

/// Population stdev of consecutive mid log-returns (σ in return space, per sample).
fn realized_vol(mids: &[f64]) -> Option<f64> {
    let rets: Vec<f64> = mids
        .windows(2)
        .filter(|w| w[0] > 0.0 && w[1] > 0.0)
        .map(|w| (w[1] / w[0]).ln())
        .collect();
    if rets.len() < 2 {
        return None;
    }
    let mean = rets.iter().sum::<f64>() / rets.len() as f64;
    let var = rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rets.len() as f64;
    Some(var.sqrt())
}

/// Per-instrument calibration estimates + summary stats (calibrate.py `calibrate_asset`).
fn calibrate_asset(recs: &[&Record], span: f64) -> Value {
    let trades = recs
        .iter()
        .copied()
        .filter(|r| matches!(r, Record::Trade(_)));
    let notional: f64 = trades
        .clone()
        .filter_map(|r| match r {
            Record::Trade(t) => Some(t.exec().price().as_f64() * t.exec().qty().as_f64()),
            _ => None,
        })
        .sum();
    // Falsy daily (span ≤ 0 or zero notional) ⇒ no extrapolation, matching the Python.
    let daily = (span > 0.0)
        .then(|| notional * SECONDS_PER_DAY / span)
        .filter(|d| *d != 0.0);
    let mids = mid_series(recs);
    let spreads: Vec<f64> = recs
        .iter()
        .copied()
        .filter_map(|r| match r {
            Record::Bbo(b) => match (b.bid(), b.ask()) {
                (Some(bid), Some(ask)) => Some(ask.price().as_f64() - bid.price().as_f64()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let mean_spread = (!spreads.is_empty())
        .then(|| round_to(spreads.iter().sum::<f64>() / spreads.len() as f64, 6));
    json!({
        "trade_count": trades.count(),
        "trade_notional_usd": round_to(notional, 2),
        "session_notional_per_day_est_usd": daily.map(|d| round_to(d, 2)),
        "vpin_bucket_usd": daily.map(|d| round_to(d / BUCKETS_PER_DAY, 2)),
        "mid_samples": mids.len(),
        "realized_vol_per_sample": realized_vol(&mids),
        "mean_spread": mean_spread,
    })
}

/// Per-asset calibration over the whole session (calibrate.py `calibrate`).
pub fn calibrate(recs: &[Record]) -> Value {
    let refs: Vec<&Record> = recs.iter().collect();
    let span = span_seconds(&refs);
    let mut by_asset: BTreeMap<u32, Vec<&Record>> = BTreeMap::new();
    for r in refs.iter().copied() {
        by_asset.entry(r.asset().index()).or_default().push(r);
    }
    let assets: Map<String, Value> = by_asset
        .iter()
        .map(|(a, rs)| (a.to_string(), calibrate_asset(rs, span)))
        .collect();
    json!({ "span_seconds": round_to(span, 3), "assets": assets, "note": NOTE })
}

/// A possibly-empty signal-CSV cell as a float (`None` when the feature was absent).
fn cell(s: &str) -> Option<f64> {
    (!s.is_empty()).then(|| s.parse().ok()).flatten()
}

/// Load a `navier signals` CSV (SIGNALS §9.3) into the `(asset, t_mono, mid, ofi)` columns the
/// price-impact fit consumes. Other columns are ignored; cells are raw strings (empty ⇒ `None`).
pub fn read_signals(path: impl AsRef<Path>) -> Result<Vec<Sample>> {
    let path = path.as_ref();
    let mut rdr =
        csv::Reader::from_path(path).with_context(|| format!("open {}", path.display()))?;
    let head = rdr.headers()?.clone();
    let at = |name: &str| {
        head.iter()
            .position(|h| h == name)
            .with_context(|| format!("signal CSV missing `{name}` column"))
    };
    let (ai, ti, mi, oi) = (at("asset")?, at("t_mono")?, at("mid")?, at("ofi")?);
    rdr.records()
        .map(|rec| {
            let rec = rec?;
            Ok(Sample::new(
                rec.get(ai).unwrap_or_default().to_string(),
                rec.get(ti).unwrap_or_default().parse().unwrap_or(0),
                cell(rec.get(mi).unwrap_or_default()),
                cell(rec.get(oi).unwrap_or_default()),
            ))
        })
        .collect()
}

/// The Cont-Kukanov-Stoikov price-impact slope `β` (§4.4) per asset, from recorded signal
/// outputs. Sample `(mid, OFI)` on a **non-overlapping** grid one OFI window apart — keeping the
/// samples independent — then regress `Δmid = β·OFI + α`. Streaming: only the grid samples are
/// retained, so a multi-million-row archive CSV fits in memory. `t_mono` is nanoseconds.
pub fn ofi_impact(samples: &[Sample], window_secs: f64) -> BTreeMap<String, Fit> {
    let window_ns = (window_secs * NS_PER_SEC) as i64;
    let mut grid: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    let mut next_t: BTreeMap<String, i64> = BTreeMap::new();
    for s in samples {
        let (Some(mid), Some(ofi)) = (s.mid(), s.ofi()) else {
            continue;
        };
        if next_t.get(s.asset()).is_none_or(|nt| s.t_mono() >= *nt) {
            grid.entry(s.asset().to_string())
                .or_default()
                .push((mid, ofi));
            next_t.insert(s.asset().to_string(), s.t_mono() + window_ns);
        }
    }
    grid.into_iter()
        .map(|(a, pts)| {
            let xs: Vec<f64> = pts.iter().skip(1).map(|p| p.1).collect();
            let ys: Vec<f64> = pts.windows(2).map(|w| w[1].0 - w[0].0).collect();
            (a, Fit::ols(&xs, &ys))
        })
        .collect()
}

/// [`ofi_impact`] as the JSON object `calibrate.py` emits under `ofi_impact` (R² rounded to 4).
pub fn ofi_impact_value(samples: &[Sample], window_secs: f64) -> Value {
    let fits: Map<String, Value> = ofi_impact(samples, window_secs)
        .into_iter()
        .map(|(a, f)| {
            let v = json!({
                "beta": f.beta(),
                "intercept": f.intercept(),
                "r2": f.r2().map(|r| round_to(r, 4)),
                "n": f.n(),
            });
            (a, v)
        })
        .collect();
    Value::Object(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");

    #[test]
    fn market_data_calibration_over_reference() {
        let recs = crate::data::load(format!("{FIXTURES}/reference.journal")).unwrap();
        let report = calibrate(&recs);
        let assets = report["assets"].as_object().unwrap();
        assert_eq!(assets.keys().collect::<Vec<_>>(), ["0"]);
        let btc = &assets["0"];
        assert_eq!(btc["trade_count"].as_u64(), Some(1));
        assert!((btc["trade_notional_usd"].as_f64().unwrap() - 100.5).abs() < 1e-6);
        assert!(report["span_seconds"].as_f64().unwrap() > 0.0);
        assert!(btc["vpin_bucket_usd"].as_f64().unwrap() > 0.0);
        assert!(btc["mid_samples"].as_u64().unwrap() >= 2);
    }

    #[test]
    fn ofi_impact_is_exact_on_synthetic_line() {
        // Δmid ≡ 2·OFI, rows spaced >1 window apart ⇒ β=2, α=0, R²=1, n=4 (5 samples − seed).
        let step = (NS_PER_SEC * 11.0) as i64;
        let ofis = [0.0, 3.0, -1.0, 5.0, 2.0];
        let mut mids = vec![100.0];
        for o in &ofis[1..] {
            mids.push(mids.last().copied().unwrap_or(0.0) + 2.0 * o);
        }
        let samples: Vec<Sample> = (0..ofis.len())
            .map(|k| Sample::new("0".into(), k as i64 * step, Some(mids[k]), Some(ofis[k])))
            .collect();
        let fit = ofi_impact(&samples, OFI_WINDOW_SECS)["0"];
        assert_eq!(fit.n(), 4);
        assert!((fit.beta().unwrap() - 2.0).abs() < 1e-9);
        assert!(fit.intercept().unwrap().abs() < 1e-9);
        assert!((fit.r2().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn ofi_impact_over_recorded_signals_is_degenerate() {
        // The 3 ms reference session yields one grid sample ⇒ n < 3 ⇒ no estimate.
        let samples = read_signals(format!("{FIXTURES}/reference.signals.csv")).unwrap();
        let assets: Vec<&str> = {
            let mut a: Vec<&str> = samples.iter().map(Sample::asset).collect();
            a.sort_unstable();
            a.dedup();
            a
        };
        assert_eq!(assets, ["0"]);
        let fit = ofi_impact(&samples, OFI_WINDOW_SECS)["0"];
        assert!(fit.n() < 3 && fit.beta().is_none());
    }
}
