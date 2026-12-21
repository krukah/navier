//! The WS frame envelope and the parse entrypoint: dispatch on `channel` to the typed
//! payload (HYPERLIQUID §2). Prices/sizes stay as strings here and are normalized to
//! `base` newtypes in [`crate::normalize`].

use serde::Deserialize;

use crate::errors::ParseError;
use crate::ws::Inbound;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    channel: String,
    data: serde_json::Value,
}

impl Inbound {
    /// Parse one WS text frame, dispatching on its `channel` to the typed payload.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let Envelope { channel, data } = serde_json::from_str::<Envelope>(text)?;
        Ok(match channel.as_str() {
            "l2Book" => Self::Book(serde_json::from_value(data)?),
            "bbo" => Self::Bbo(serde_json::from_value(data)?),
            "trades" => Self::Trades(serde_json::from_value(data)?),
            "activeAssetCtx" => Self::AssetCtx(serde_json::from_value(data)?),
            "orderUpdates" => Self::OrderUpdates(serde_json::from_value(data)?),
            "userFills" => Self::UserFills(serde_json::from_value(data)?),
            _ => Self::Other,
        })
    }
}
