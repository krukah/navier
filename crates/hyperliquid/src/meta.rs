//! The `meta` info query: the HL perp universe. POST `/info` `{"type":"meta"}` returns the
//! asset list; an asset's position in that list is its `AssetId` (BTC = 0 on mainnet). We
//! normalize it to `base::Instrument`s, the config-driven universe validates against
//! (ADR-0005). Parsing is split out so it tests without a network.

use base::{AssetId, Instrument};
use serde::Deserialize;

use crate::errors::MetaError;

#[derive(Deserialize)]
struct Meta {
    universe: Vec<MetaAsset>,
}

#[derive(Deserialize)]
struct MetaAsset {
    name: String,
    #[serde(rename = "szDecimals")]
    sz_decimals: u8,
    #[serde(rename = "maxLeverage")]
    max_leverage: u8,
}

/// Parse a `meta` response body into instruments, asset id = position in the universe.
pub fn parse_universe(body: &str) -> Result<Vec<Instrument>, MetaError> {
    let meta: Meta = serde_json::from_str(body)?;
    Ok(meta
        .universe
        .into_iter()
        .enumerate()
        .map(|(i, a)| {
            Instrument::new(
                AssetId::new(i as u32),
                a.name,
                a.sz_decimals,
                a.max_leverage,
            )
        })
        .collect())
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
