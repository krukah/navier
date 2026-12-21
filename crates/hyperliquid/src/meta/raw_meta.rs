//! The `meta` info query: the HL perp universe. POST `/info` `{"type":"meta"}` returns the asset
//! list; an asset's position in that list is its `AssetId` (BTC = 0 on mainnet), normalized to the
//! `base::Instrument`s the config-driven universe validates against.

use std::collections::HashMap;

use base::{AssetId, Instrument, MarginTier};
use serde::Deserialize;

use crate::Info;
use crate::errors::MetaError;
use crate::meta::{MarginTable, MetaAsset};

/// A `meta` response body as the venue sends it.
#[derive(Deserialize)]
pub(crate) struct RawMeta {
    universe: Vec<MetaAsset>,
    #[serde(rename = "marginTables", default)]
    margin_tables: Vec<(u32, MarginTable)>,
}

impl RawMeta {
    /// The instruments, asset id = position in the universe. Each `marginTableId` resolves into the
    /// shared `marginTables`; absent tiers leave the instrument with its flat `maxLeverage`.
    fn instruments(self) -> Vec<Instrument> {
        let Self {
            universe,
            margin_tables,
        } = self;
        let tiers = margin_tables
            .into_iter()
            .map(|(id, table)| (id, table.tiers()))
            .collect::<HashMap<u32, Vec<MarginTier>>>();
        universe
            .into_iter()
            .enumerate()
            .map(|(i, a)| {
                let tiers = tiers.get(&a.margin_table_id()).cloned().unwrap_or_default();
                a.instrument(AssetId::new(i as u32), tiers)
            })
            .collect()
    }
}

impl Info {
    /// Parse a `meta` response body into instruments.
    pub fn parse_universe(body: &str) -> Result<Vec<Instrument>, MetaError> {
        Ok(serde_json::from_str::<RawMeta>(body)?.instruments())
    }

    /// Fetch and normalize the perp universe.
    pub async fn universe(&self) -> Result<Vec<Instrument>, MetaError> {
        let body = self.query(&serde_json::json!({ "type": "meta" })).await?;
        Self::parse_universe(&body)
    }
}
