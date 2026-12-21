//! The `openOrders` info query: the account's resting orders. Fetched to clear the book on the live
//! trader's startup and graceful shutdown — each is cancelled by `(asset, oid)`.

use crate::Info;
use crate::account::RawOpenOrder;
use crate::errors::MetaError;

/// One resting order from `openOrders` — its instrument and venue order id, enough to cancel it.
pub struct OpenOrder {
    coin: String,
    oid: u64,
}

impl OpenOrder {
    /// The instrument symbol (e.g. `"ETH"`).
    #[must_use]
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// The venue order id.
    #[must_use]
    pub fn oid(&self) -> u64 {
        self.oid
    }
}

impl OpenOrder {
    pub(crate) fn new(coin: String, oid: u64) -> Self {
        Self { coin, oid }
    }

    /// Parse an `openOrders` response body into `(coin, oid)` orders.
    pub fn parse_list(body: &str) -> Result<Vec<Self>, MetaError> {
        let raw: Vec<RawOpenOrder> = serde_json::from_str(body)?;
        Ok(raw.into_iter().map(Self::from).collect())
    }
}

impl Info {
    /// Fetch `user`'s resting orders (`openOrders`) — cleared by `(asset, oid)` on startup/shutdown.
    pub async fn open_orders(&self, user: &str) -> Result<Vec<OpenOrder>, MetaError> {
        let body = self
            .query(&serde_json::json!({ "type": "openOrders", "user": user }))
            .await?;
        OpenOrder::parse_list(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::OpenOrder;

    #[test]
    fn parses_open_orders_to_coin_and_oid() {
        let body = r#"[
            {"coin":"ETH","side":"B","limitPx":"1622.0","sz":"0.01","oid":123},
            {"coin":"ETH","side":"A","limitPx":"1624.0","sz":"0.01","oid":456}
        ]"#;
        let o = OpenOrder::parse_list(body).unwrap();
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].coin(), "ETH");
        assert_eq!(o[0].oid(), 123);
        assert_eq!(o[1].oid(), 456);
        assert!(OpenOrder::parse_list("[]").unwrap().is_empty());
    }
}
