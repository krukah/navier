//! The `openOrders` info query: the account's resting orders. Fetched to clear the book on the live
//! trader's startup and graceful shutdown — each is cancelled by `(asset, oid)`.

use serde::Deserialize;

use crate::errors::MetaError;

/// One resting order from `openOrders` — its instrument and venue order id, enough to cancel it.
pub struct OpenOrder {
    coin: String,
    oid: u64,
}

impl OpenOrder {
    /// The instrument symbol (e.g. `"ETH"`).
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// The venue order id.
    pub fn oid(&self) -> u64 {
        self.oid
    }
}

#[derive(Deserialize)]
struct RawOpenOrder {
    coin: String,
    oid: u64,
}

/// Parse an `openOrders` response body into `(coin, oid)` orders.
pub fn parse_open_orders(body: &str) -> Result<Vec<OpenOrder>, MetaError> {
    let raw: Vec<RawOpenOrder> = serde_json::from_str(body)?;
    Ok(raw
        .into_iter()
        .map(|r| OpenOrder {
            coin: r.coin,
            oid: r.oid,
        })
        .collect())
}

/// Fetch the account's resting orders (`openOrders`) from the `info` endpoint — used to clear the
/// book on startup / shutdown (the live trader cancels these by `(asset, oid)`).
pub async fn open_orders(info_url: &str, user: &str) -> Result<Vec<OpenOrder>, MetaError> {
    let body = reqwest::Client::new()
        .post(info_url)
        .json(&serde_json::json!({ "type": "openOrders", "user": user }))
        .send()
        .await?
        .text()
        .await?;
    parse_open_orders(&body)
}

#[cfg(test)]
mod tests {
    use super::parse_open_orders;

    #[test]
    fn parses_open_orders_to_coin_and_oid() {
        let body = r#"[
            {"coin":"ETH","side":"B","limitPx":"1622.0","sz":"0.01","oid":123},
            {"coin":"ETH","side":"A","limitPx":"1624.0","sz":"0.01","oid":456}
        ]"#;
        let o = parse_open_orders(body).unwrap();
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].coin(), "ETH");
        assert_eq!(o[0].oid(), 123);
        assert_eq!(o[1].oid(), 456);
        assert!(parse_open_orders("[]").unwrap().is_empty());
    }
}
