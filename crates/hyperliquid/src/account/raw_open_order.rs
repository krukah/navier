use serde::Deserialize;

use crate::account::OpenOrder;

/// One `openOrders` element as the venue sends it; extra fields are dropped.
#[derive(Deserialize)]
pub(crate) struct RawOpenOrder {
    coin: String,
    oid: u64,
}

impl From<RawOpenOrder> for OpenOrder {
    fn from(raw: RawOpenOrder) -> Self {
        Self::new(raw.coin, raw.oid)
    }
}
