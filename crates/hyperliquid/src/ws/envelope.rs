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

/// Parse one WS text frame, dispatching on its `channel` to the typed payload.
pub fn parse_message(text: &str) -> Result<Inbound, ParseError> {
    let envelope: Envelope = serde_json::from_str(text)?;
    Ok(match envelope.channel.as_str() {
        "l2Book" => Inbound::Book(serde_json::from_value(envelope.data)?),
        "bbo" => Inbound::Bbo(serde_json::from_value(envelope.data)?),
        "trades" => Inbound::Trades(serde_json::from_value(envelope.data)?),
        "activeAssetCtx" => Inbound::AssetCtx(serde_json::from_value(envelope.data)?),
        "orderUpdates" => Inbound::OrderUpdates(serde_json::from_value(envelope.data)?),
        "userFills" => Inbound::UserFills(serde_json::from_value(envelope.data)?),
        _ => Inbound::Other,
    })
}
