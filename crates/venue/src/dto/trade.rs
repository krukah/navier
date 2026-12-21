//! A public trade print, normalized to `base` vocabulary. A sketch.

use base::{AssetId, Exec, Side};

/// A public trade print.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trade {
    asset: AssetId,
    aggressor: Side,
    exec: Exec,
}

impl Trade {
    /// A print on `asset` where `aggressor` crossed the spread for `exec`.
    #[must_use]
    pub fn new(asset: AssetId, aggressor: Side, exec: Exec) -> Self {
        Self { asset, aggressor, exec }
    }

    /// Instrument the trade occurred on.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Aggressor side (the side that crossed the spread).
    #[must_use]
    pub fn aggressor(&self) -> Side {
        self.aggressor
    }

    /// Executed price and size.
    #[must_use]
    pub fn exec(&self) -> Exec {
        self.exec
    }
}
