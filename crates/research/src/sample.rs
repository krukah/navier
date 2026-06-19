//! One `(asset, monotonic-ns, mid, OFI)` sample — the signal-CSV columns `ofi_impact` regresses.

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
    pub fn new(asset: String, t_mono: i64, mid: Option<f64>, ofi: Option<f64>) -> Self {
        Self {
            asset,
            t_mono,
            mid,
            ofi,
        }
    }

    /// The instrument key — the `AssetId` index as recorded in the CSV.
    pub fn asset(&self) -> &str {
        &self.asset
    }

    /// The monotonic timestamp in nanoseconds.
    pub fn t_mono(&self) -> i64 {
        self.t_mono
    }

    /// The mid price `M`, or `None` if absent.
    pub fn mid(&self) -> Option<f64> {
        self.mid
    }

    /// The rolling OFI, or `None` if absent.
    pub fn ofi(&self) -> Option<f64> {
        self.ofi
    }
}
