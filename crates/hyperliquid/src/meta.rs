//! The `meta` info query: the HL perp universe. POST `/info` `{"type":"meta"}` returns the
//! asset list; an asset's position in that list is its `AssetId` (BTC = 0 on mainnet). We
//! normalize it to `base::Instrument`s, the config-driven universe validates against
//! (ADR-0005). Parsing is split out so it tests without a network.

use std::collections::HashMap;

use base::{AssetId, Instrument, MarginTier, Notional};
use serde::Deserialize;

use crate::errors::MetaError;

#[derive(Deserialize)]
struct Meta {
    universe: Vec<MetaAsset>,
    #[serde(rename = "marginTables", default)]
    margin_tables: Vec<(u32, MarginTable)>,
}

#[derive(Deserialize)]
struct MetaAsset {
    name: String,
    #[serde(rename = "szDecimals")]
    sz_decimals: u8,
    #[serde(rename = "maxLeverage")]
    max_leverage: u8,
    #[serde(rename = "marginTableId", default)]
    margin_table_id: u32,
}

/// A `marginTables` entry: a description plus the ordered leverage step-down tiers.
#[derive(Deserialize)]
struct MarginTable {
    #[serde(rename = "marginTiers", default)]
    margin_tiers: Vec<RawTier>,
}

#[derive(Deserialize)]
struct RawTier {
    #[serde(rename = "lowerBound")]
    lower_bound: String,
    #[serde(rename = "maxLeverage")]
    max_leverage: u8,
}

/// Parse a `meta` response body into instruments, asset id = position in the universe. Each asset's
/// `marginTableId` resolves into the shared `marginTables` for its per-notional leverage tiers
/// (absent/unparseable tiers leave the instrument with just its flat `maxLeverage`).
pub fn parse_universe(body: &str) -> Result<Vec<Instrument>, MetaError> {
    let meta: Meta = serde_json::from_str(body)?;
    let tiers: HashMap<u32, Vec<MarginTier>> = meta
        .margin_tables
        .into_iter()
        .map(|(id, table)| (id, table.tiers()))
        .collect();
    Ok(meta
        .universe
        .into_iter()
        .enumerate()
        .map(|(i, a)| {
            Instrument::builder(AssetId::new(i as u32), a.name)
                .sz_decimals(a.sz_decimals)
                .max_leverage(a.max_leverage)
                .margin_tiers(tiers.get(&a.margin_table_id).cloned().unwrap_or_default())
                .build()
        })
        .collect())
}

impl MarginTable {
    /// Convert the raw tiers to [`MarginTier`]s, dropping any whose `lowerBound` won't parse.
    fn tiers(self) -> Vec<MarginTier> {
        self.margin_tiers
            .into_iter()
            .filter_map(|t| {
                Some(MarginTier::new(
                    Notional::from_decimal(&t.lower_bound).ok()?,
                    t.max_leverage,
                ))
            })
            .collect()
    }
}

/// Fetch and normalize the perp universe from the info endpoint (e.g.
/// `https://api.hyperliquid.xyz/info`).
pub async fn fetch_universe(info_url: &str) -> Result<Vec<Instrument>, MetaError> {
    let body = reqwest::Client::new()
        .post(info_url)
        .json(&serde_json::json!({ "type": "meta" }))
        .send()
        .await?
        .text()
        .await?;
    parse_universe(&body)
}
