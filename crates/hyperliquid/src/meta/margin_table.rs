use base::{MarginTier, Notional};
use serde::Deserialize;

use crate::meta::RawTier;

/// A `marginTables` entry: the ordered leverage step-down tiers (the description is dropped).
#[derive(Deserialize)]
pub(crate) struct MarginTable {
    #[serde(rename = "marginTiers", default)]
    margin_tiers: Vec<RawTier>,
}

impl MarginTable {
    /// Convert the raw tiers to [`MarginTier`]s, dropping any whose `lowerBound` won't parse.
    pub(crate) fn tiers(self) -> Vec<MarginTier> {
        self.margin_tiers()
            .iter()
            .filter_map(|t| Some(MarginTier::new(Notional::from_decimal(t.lower_bound()).ok()?, t.max_leverage())))
            .collect()
    }

    const fn margin_tiers(&self) -> &[RawTier] {
        self.margin_tiers.as_slice()
    }
}
