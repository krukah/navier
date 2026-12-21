//! One resting order row.

/// One resting order — its instrument and venue order id, enough to display and cancel it.
#[derive(Clone, Debug)]
pub struct RestingOrder {
    coin: String,
    oid: u64,
}

impl RestingOrder {
    /// Build a resting-order row.
    pub fn new(coin: impl Into<String>, oid: u64) -> Self {
        Self { coin: coin.into(), oid }
    }

    /// The instrument symbol.
    #[must_use]
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// The venue order id — the cancel handle.
    #[must_use]
    pub fn oid(&self) -> u64 {
        self.oid
    }
}
