//! Cross-margin parameters for the sim's forced-liquidation check. `sim` has no venue to poll for
//! liquidation prices, so it computes maintenance margin locally from the universe's per-asset
//! leverage (`base::CrossMargin`), tier-aware via [`Instrument::max_leverage_at`].

use std::collections::BTreeMap;

use base::{AssetId, CrossMargin, Instrument, Universe};

use crate::float::Float;

/// Per-asset margin parameters, keyed by [`AssetId`]. Built from the validated universe.
pub struct MarginModel {
    instruments: BTreeMap<AssetId, Instrument>,
}

impl MarginModel {
    /// Build from the validated universe — one entry per tradable instrument.
    #[must_use]
    pub fn new(universe: &Universe) -> Self {
        Self {
            instruments: universe.instruments().iter().map(|i| (i.asset(), i.clone())).collect(),
        }
    }

    /// Maintenance margin (USD) required for an open position of `notional` USD on `asset`, applying
    /// the per-notional leverage tier. Unknown asset → `0` (no margin charged).
    #[must_use]
    pub fn maintenance_margin(&self, asset: AssetId, notional: f64) -> f64 {
        self.instruments().get(&asset).map_or(0.0, |i| {
            let bucket = Float::notional(notional.abs());
            CrossMargin::new(i.max_leverage_at(bucket)).maintenance(notional)
        })
    }

    const fn instruments(&self) -> &BTreeMap<AssetId, Instrument> {
        &self.instruments
    }
}
