//! Per-asset signal columns from a `navier signals` CSV — the columnar frame every viz figure
//! draws from. Struct-of-arrays, time re-based to 0 at each asset's first row; a row missing a
//! cell pushes `NaN` so the columns stay length-aligned (figures skip `NaN` per panel). Shares
//! the header-lookup / `cell` parsing shape with [`microprice`](crate::microprice).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};

/// One asset's parallel, time-aligned signal columns. Built by [`Signals::load`].
#[derive(Default)]
pub struct Signals {
    t: Vec<f64>,
    mid: Vec<f64>,
    cvd: Vec<f64>,
    ofi: Vec<f64>,
    vpin: Vec<f64>,
    imb: Vec<f64>,
    micro: Vec<f64>,
}

impl Signals {
    /// Load every asset's columns from a `navier signals` CSV, keyed by the recorded `AssetId`.
    /// Time is re-based per asset to seconds since its first row.
    pub fn load(path: impl AsRef<Path>) -> Result<BTreeMap<String, Self>> {
        let path = path.as_ref();
        let mut rdr =
            csv::Reader::from_path(path).with_context(|| format!("open {}", path.display()))?;
        let head = rdr.headers()?.clone();
        let at = |name: &str| {
            head.iter()
                .position(|h| h == name)
                .with_context(|| format!("signal CSV missing `{name}` column"))
        };
        let col = [
            at("t_mono")?,
            at("asset")?,
            at("mid")?,
            at("cvd")?,
            at("ofi")?,
            at("vpin")?,
            at("imbalance")?,
            at("microprice")?,
        ];
        let mut out: BTreeMap<String, Self> = BTreeMap::new();
        let mut base: BTreeMap<String, f64> = BTreeMap::new();
        for rec in rdr.records() {
            let rec = rec?;
            let asset = rec.get(col[1]).unwrap_or_default().to_string();
            let t = rec
                .get(col[0])
                .unwrap_or_default()
                .parse::<f64>()
                .unwrap_or(0.0)
                / 1e9;
            let t0 = *base.entry(asset.clone()).or_insert(t);
            let s = out.entry(asset).or_default();
            s.t.push(t - t0);
            s.mid.push(cell(rec.get(col[2])));
            s.cvd.push(cell(rec.get(col[3])));
            s.ofi.push(cell(rec.get(col[4])));
            s.vpin.push(cell(rec.get(col[5])));
            s.imb.push(cell(rec.get(col[6])));
            s.micro.push(cell(rec.get(col[7])));
        }
        Ok(out)
    }

    /// The row count.
    pub fn len(&self) -> usize {
        self.t.len()
    }

    /// Whether the asset has no rows.
    pub fn is_empty(&self) -> bool {
        self.t.is_empty()
    }

    /// Monotonic time, seconds since the asset's first row.
    pub fn t(&self) -> &[f64] {
        &self.t
    }

    /// Mid price `M`.
    pub fn mid(&self) -> &[f64] {
        &self.mid
    }

    /// Cumulative volume delta `CVD`.
    pub fn cvd(&self) -> &[f64] {
        &self.cvd
    }

    /// Rolling order-flow imbalance `OFI`.
    pub fn ofi(&self) -> &[f64] {
        &self.ofi
    }

    /// VPIN toxicity (`NaN` until the volume buckets fill).
    pub fn vpin(&self) -> &[f64] {
        &self.vpin
    }

    /// Best-level imbalance `I ∈ [0, 1]`.
    pub fn imb(&self) -> &[f64] {
        &self.imb
    }

    /// Microprice `= M + g(I, S)`.
    pub fn micro(&self) -> &[f64] {
        &self.micro
    }
}

/// A non-empty CSV cell as `f64`; empty or unparseable → `NaN` (keeps columns length-aligned).
fn cell(s: Option<&str>) -> f64 {
    s.filter(|c| !c.is_empty())
        .and_then(|c| c.parse().ok())
        .unwrap_or(f64::NAN)
}
