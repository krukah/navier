//! The `allMids` info query: the venue's current mid price per coin. Read by the one-shot manual
//! order/flatten tooling to price a marketable IOC through the book; control plane, never the hot
//! path (the engine prices off the reconstructed book, not this REST read).

use std::collections::HashMap;

use crate::Info;
use crate::errors::MetaError;

impl Info {
    /// Parse an `allMids` response body (`{coin: mid_string}`) into `coin → mid` floats.
    pub fn parse_mids(body: &str) -> Result<HashMap<String, f64>, MetaError> {
        let raw: HashMap<String, String> = serde_json::from_str(body)?;
        Ok(raw
            .into_iter()
            .filter_map(|(coin, mid)| mid.parse().ok().map(|m| (coin, m)))
            .collect())
    }

    /// Fetch every coin's mid (`allMids`).
    pub async fn all_mids(&self) -> Result<HashMap<String, f64>, MetaError> {
        let body = self.query(&serde_json::json!({ "type": "allMids" })).await?;
        Self::parse_mids(&body)
    }
}

#[cfg(test)]
mod tests {
    use crate::Info;

    #[test]
    fn parses_coin_mids() {
        let mids = Info::parse_mids(r#"{"ETH":"1581.2","BTC":"65000.0"}"#).unwrap();
        assert_eq!(mids["ETH"], 1581.2);
        assert_eq!(mids["BTC"], 65000.0);
        assert!(Info::parse_mids("{}").unwrap().is_empty());
    }
}
