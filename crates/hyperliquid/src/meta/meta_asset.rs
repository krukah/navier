use base::{AssetId, Instrument, MarginTier};
use serde::Deserialize;

/// One `universe` entry of the `meta` response.
#[derive(Deserialize)]
pub(crate) struct MetaAsset {
    name: String,
    #[serde(rename = "szDecimals")]
    sz_decimals: u8,
    #[serde(rename = "maxLeverage")]
    max_leverage: u8,
    #[serde(rename = "marginTableId", default)]
    margin_table_id: u32,
}

impl MetaAsset {
    /// The `marginTables` id this asset's leverage tiers live under.
    pub(crate) fn margin_table_id(&self) -> u32 {
        self.margin_table_id
    }

    /// The instrument at `asset`, carrying `tiers`.
    pub(crate) fn instrument(self, asset: AssetId, tiers: Vec<MarginTier>) -> Instrument {
        Instrument::builder(asset, self.name())
            .sz_decimals(self.sz_decimals())
            .max_leverage(self.max_leverage())
            .margin_tiers(tiers)
            .build()
    }

    const fn max_leverage(&self) -> u8 {
        self.max_leverage
    }

    const fn name(&self) -> &str {
        self.name.as_str()
    }

    const fn sz_decimals(&self) -> u8 {
        self.sz_decimals
    }
}
