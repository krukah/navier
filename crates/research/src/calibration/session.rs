//! Fit the SIGNALS §10 priors from a recorded session, ported from `calibrate.py`. The journal
//! alone yields the VPIN volume-bucket `V` (ELO convention) plus volatility / spread stats that
//! sanity-check the σ and microprice priors; the OFI slope comes from [`Fit::ofi_impact`].
//!
//! [`Fit::ofi_impact`]: crate::Fit::ofi_impact

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::data::Record;
use crate::num::{Real, Round};

const BUCKETS_PER_DAY: f64 = 50.0; // ELO VPIN convention: bucket V = avg daily volume / 50
const SECONDS_PER_DAY: f64 = 86_400.0;

const NOTE: &str = "vpin_bucket_usd replaces SubstrateConfig.vpin_bucket; n=50, σ_ΔP window=n. \
OFI β (§4.4) and microprice g(I,S) (§2.3) are appended from the signals CSV when one is given.";

/// A borrowed run of journal records — a whole session, or one asset's slice of it.
pub struct Session<'a> {
    recs: Vec<&'a Record>,
}

impl<'a> Session<'a> {
    /// The session over every record, in event order.
    #[must_use]
    pub fn new(recs: &'a [Record]) -> Self {
        Self {
            recs: recs.iter().collect(),
        }
    }

    /// Per-asset calibration over the whole session (calibrate.py `calibrate`).
    #[must_use]
    pub fn report(&self) -> Value {
        let span = self.span_seconds();
        let mut by_asset: BTreeMap<u32, Session<'a>> = BTreeMap::new();
        for r in self.recs().iter().copied() {
            by_asset
                .entry(r.asset().index())
                .or_insert_with(|| Session { recs: Vec::new() })
                .recs_mut()
                .push(r);
        }
        let assets = by_asset
            .iter()
            .map(|(a, s)| (a.to_string(), s.asset_report(span)))
            .collect::<Map<String, Value>>();
        json!({ "span_seconds": span.round_to(3), "assets": assets, "note": NOTE })
    }

    /// Wall-clock span of the session in seconds (the only cross-record absolute clock).
    fn span_seconds(&self) -> f64 {
        if self.recs().len() < 2 {
            return 0.0;
        }
        let walls = self.recs().iter().map(|r| r.wall_ms());
        let lo = walls.clone().min().unwrap_or(0);
        let hi = walls.max().unwrap_or(0);
        hi.saturating_sub(lo).real() / 1000.0
    }

    /// Time-ordered mid prices from BBO + snapshot records (records are already in event order).
    fn mids(&self) -> Vec<f64> {
        let mut mids = Vec::new();
        for r in self.recs().iter().copied() {
            match r {
                Record::Bbo(b) => {
                    if let (Some(bid), Some(ask)) = (b.bid(), b.ask()) {
                        mids.push(f64::midpoint(bid.price().as_f64(), ask.price().as_f64()));
                    }
                }
                Record::Snapshot(s) if !s.bids().is_empty() && !s.asks().is_empty() => {
                    let bid = s.bids().iter().map(|l| l.price().as_f64()).fold(f64::MIN, f64::max);
                    let ask = s.asks().iter().map(|l| l.price().as_f64()).fold(f64::MAX, f64::min);
                    mids.push(f64::midpoint(bid, ask));
                }
                _ => {}
            }
        }
        mids
    }

    /// Population stdev of consecutive mid log-returns (σ in return space, per sample).
    fn realized_vol(mids: &[f64]) -> Option<f64> {
        let rets = mids
            .windows(2)
            .filter(|w| w[0] > 0.0 && w[1] > 0.0)
            .map(|w| (w[1] / w[0]).ln())
            .collect::<Vec<f64>>();
        if rets.len() < 2 {
            return None;
        }
        let mean = rets.iter().sum::<f64>() / rets.len().real();
        let var = rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rets.len().real();
        Some(var.sqrt())
    }

    /// Per-instrument calibration estimates + summary stats (calibrate.py `calibrate_asset`).
    fn asset_report(&self, span: f64) -> Value {
        let trades = self.recs().iter().copied().filter(|r| matches!(r, Record::Trade(_)));
        let notional = trades
            .clone()
            .filter_map(|r| match r {
                Record::Trade(t) => Some(t.exec().price().as_f64() * t.exec().qty().as_f64()),
                _ => None,
            })
            .sum::<f64>();
        // Falsy daily (span ≤ 0 or zero notional) ⇒ no extrapolation, matching the Python.
        let daily = (span > 0.0)
            .then(|| notional * SECONDS_PER_DAY / span)
            .filter(|d| *d != 0.0);
        let mids = self.mids();
        let spreads = self
            .recs()
            .iter()
            .copied()
            .filter_map(|r| match r {
                Record::Bbo(b) => match (b.bid(), b.ask()) {
                    (Some(bid), Some(ask)) => Some(ask.price().as_f64() - bid.price().as_f64()),
                    _ => None,
                },
                _ => None,
            })
            .collect::<Vec<f64>>();
        let mean_spread =
            (!spreads.is_empty()).then(|| (spreads.iter().sum::<f64>() / spreads.len().real()).round_to(6));
        json!({
            "trade_count": trades.count(),
            "trade_notional_usd": notional.round_to(2),
            "session_notional_per_day_est_usd": daily.map(|d| d.round_to(2)),
            "vpin_bucket_usd": daily.map(|d| (d / BUCKETS_PER_DAY).round_to(2)),
            "mid_samples": mids.len(),
            "realized_vol_per_sample": Self::realized_vol(&mids),
            "mean_spread": mean_spread,
        })
    }

    const fn recs(&self) -> &[&'a Record] {
        self.recs.as_slice()
    }

    fn recs_mut(&mut self) -> &mut Vec<&'a Record> {
        &mut self.recs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_data_calibration_over_reference() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
        let recs = Record::load(format!("{fixtures}/reference.journal")).unwrap();
        let report = Session::new(&recs).report();
        let assets = report["assets"].as_object().unwrap();
        assert_eq!(assets.keys().collect::<Vec<_>>(), ["0"]);
        let btc = &assets["0"];
        assert_eq!(btc["trade_count"].as_u64(), Some(1));
        assert!((btc["trade_notional_usd"].as_f64().unwrap() - 100.5).abs() < 1e-6);
        assert!(report["span_seconds"].as_f64().unwrap() > 0.0);
        assert!(btc["vpin_bucket_usd"].as_f64().unwrap() > 0.0);
        assert!(btc["mid_samples"].as_u64().unwrap() >= 2);
    }
}
