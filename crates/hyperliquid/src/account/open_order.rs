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
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// The venue order id.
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
