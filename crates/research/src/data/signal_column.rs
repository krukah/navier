//! The `navier signals` CSV columns the research readers look up by header name.

use std::fmt;

/// A signal-CSV column, named as its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalColumn {
    /// Monotonic timestamp, nanoseconds.
    TMono,
    /// The `AssetId` index.
    Asset,
    /// Mid price.
    Mid,
    /// Cumulative volume delta.
    Cvd,
    /// Rolling order-flow imbalance.
    Ofi,
    /// VPIN toxicity.
    Vpin,
    /// Best-level imbalance.
    Imbalance,
    /// Microprice.
    Microprice,
}

impl SignalColumn {
    /// The CSV header naming this column.
    #[must_use]
    pub fn header(self) -> &'static str {
        match self {
            Self::TMono => "t_mono",
            Self::Asset => "asset",
            Self::Mid => "mid",
            Self::Cvd => "cvd",
            Self::Ofi => "ofi",
            Self::Vpin => "vpin",
            Self::Imbalance => "imbalance",
            Self::Microprice => "microprice",
        }
    }
}

impl fmt::Display for SignalColumn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.header())
    }
}
