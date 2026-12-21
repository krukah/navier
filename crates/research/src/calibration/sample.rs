//! One `(asset, monotonic-ns, mid, OFI)` sample — the signal-CSV columns `ofi_impact` regresses.

use std::path::Path;

use crate::ResearchError;
use crate::data::{SignalColumn, SignalCsv};

/// A signal-output row reduced to the columns the OFI price-impact fit needs. `mid`/`ofi` are
/// `None` when the source cell was empty (the feature was absent at that event).
#[derive(Clone, Debug)]
pub struct Sample {
    asset: String,
    t_mono: i64,
    mid: Option<f64>,
    ofi: Option<f64>,
}

impl Sample {
    /// A sample from its four columns.
    #[must_use]
    pub fn new(asset: String, t_mono: i64, mid: Option<f64>, ofi: Option<f64>) -> Self {
        Self {
            asset,
            t_mono,
            mid,
            ofi,
        }
    }

    /// Load a `navier signals` CSV into the `(asset, t_mono, mid, ofi)` columns the price-impact
    /// fit consumes. Other columns are ignored; an empty cell reads as `None`.
    pub fn read(path: impl AsRef<Path>) -> Result<Vec<Self>, ResearchError> {
        let mut csv = SignalCsv::open(path.as_ref())?;
        let (ai, ti, mi, oi) = (
            csv.column(SignalColumn::Asset)?,
            csv.column(SignalColumn::TMono)?,
            csv.column(SignalColumn::Mid)?,
            csv.column(SignalColumn::Ofi)?,
        );
        csv.records()
            .map(|rec| {
                let rec = rec?;
                Ok(Self::new(
                    rec.get(ai).unwrap_or_default().to_string(),
                    rec.get(ti).unwrap_or_default().parse().unwrap_or(0),
                    Self::cell(rec.get(mi).unwrap_or_default()),
                    Self::cell(rec.get(oi).unwrap_or_default()),
                ))
            })
            .collect()
    }

    /// A possibly-empty signal-CSV cell as a float (`None` when the feature was absent).
    fn cell(s: &str) -> Option<f64> {
        (!s.is_empty()).then(|| s.parse().ok()).flatten()
    }

    /// The instrument key — the `AssetId` index as recorded in the CSV.
    #[must_use]
    pub fn asset(&self) -> &str {
        &self.asset
    }

    /// The monotonic timestamp in nanoseconds.
    #[must_use]
    pub fn t_mono(&self) -> i64 {
        self.t_mono
    }

    /// The mid price `M`, or `None` if absent.
    #[must_use]
    pub fn mid(&self) -> Option<f64> {
        self.mid
    }

    /// The rolling OFI, or `None` if absent.
    #[must_use]
    pub fn ofi(&self) -> Option<f64> {
        self.ofi
    }
}
