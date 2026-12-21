//! Per-asset signal columns from a `navier signals` CSV — the columnar frame every viz figure
//! draws from. Struct-of-arrays, time re-based to 0 at each asset's first row; a row missing a
//! cell pushes `NaN` so the columns stay length-aligned (figures skip `NaN` per panel).

use std::collections::BTreeMap;
use std::path::Path;

use crate::ResearchError;
use crate::data::{SignalColumn, SignalCsv};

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
    pub fn load(path: impl AsRef<Path>) -> Result<BTreeMap<String, Self>, ResearchError> {
        let mut csv = SignalCsv::open(path.as_ref())?;
        let col = [
            csv.column(SignalColumn::TMono)?,
            csv.column(SignalColumn::Asset)?,
            csv.column(SignalColumn::Mid)?,
            csv.column(SignalColumn::Cvd)?,
            csv.column(SignalColumn::Ofi)?,
            csv.column(SignalColumn::Vpin)?,
            csv.column(SignalColumn::Imbalance)?,
            csv.column(SignalColumn::Microprice)?,
        ];
        let mut out: BTreeMap<String, Self> = BTreeMap::new();
        let mut base: BTreeMap<String, f64> = BTreeMap::new();
        for rec in csv.records() {
            let rec = rec?;
            let asset = rec.get(col[1]).unwrap_or_default().to_string();
            let t = rec.get(col[0]).unwrap_or_default().parse::<f64>().unwrap_or(0.0) / 1e9;
            let t0 = *base.entry(asset.clone()).or_insert(t);
            let s = out.entry(asset).or_default();
            s.t_mut().push(t - t0);
            s.mid_mut().push(Self::cell(rec.get(col[2])));
            s.cvd_mut().push(Self::cell(rec.get(col[3])));
            s.ofi_mut().push(Self::cell(rec.get(col[4])));
            s.vpin_mut().push(Self::cell(rec.get(col[5])));
            s.imb_mut().push(Self::cell(rec.get(col[6])));
            s.micro_mut().push(Self::cell(rec.get(col[7])));
        }
        Ok(out)
    }

    /// The row count.
    #[must_use]
    pub fn len(&self) -> usize {
        self.t.len()
    }

    /// Whether the asset has no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.t.is_empty()
    }

    /// Monotonic time, seconds since the asset's first row.
    #[must_use]
    pub fn t(&self) -> &[f64] {
        &self.t
    }

    /// Mid price `M`.
    #[must_use]
    pub fn mid(&self) -> &[f64] {
        &self.mid
    }

    /// Cumulative volume delta `CVD`.
    #[must_use]
    pub fn cvd(&self) -> &[f64] {
        &self.cvd
    }

    /// Rolling order-flow imbalance `OFI`.
    #[must_use]
    pub fn ofi(&self) -> &[f64] {
        &self.ofi
    }

    /// VPIN toxicity (`NaN` until the volume buckets fill).
    #[must_use]
    pub fn vpin(&self) -> &[f64] {
        &self.vpin
    }

    /// Best-level imbalance `I ∈ [0, 1]`.
    #[must_use]
    pub fn imb(&self) -> &[f64] {
        &self.imb
    }

    /// Microprice `= M + g(I, S)`.
    #[must_use]
    pub fn micro(&self) -> &[f64] {
        &self.micro
    }

    /// A non-empty CSV cell as `f64`; empty or unparseable → `NaN` (keeps columns length-aligned).
    fn cell(s: Option<&str>) -> f64 {
        s.filter(|c| !c.is_empty())
            .and_then(|c| c.parse().ok())
            .unwrap_or(f64::NAN)
    }

    fn t_mut(&mut self) -> &mut Vec<f64> {
        &mut self.t
    }

    fn mid_mut(&mut self) -> &mut Vec<f64> {
        &mut self.mid
    }

    fn cvd_mut(&mut self) -> &mut Vec<f64> {
        &mut self.cvd
    }

    fn ofi_mut(&mut self) -> &mut Vec<f64> {
        &mut self.ofi
    }

    fn vpin_mut(&mut self) -> &mut Vec<f64> {
        &mut self.vpin
    }

    fn imb_mut(&mut self) -> &mut Vec<f64> {
        &mut self.imb
    }

    fn micro_mut(&mut self) -> &mut Vec<f64> {
        &mut self.micro
    }
}
