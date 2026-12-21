use serde::Deserialize;

use crate::account::OpenOrder;

/// One `openOrders` element as the venue sends it; extra fields are dropped.
#[derive(Deserialize)]
pub(crate) struct RawOpenOrder {
    coin: String,
    oid: u64,
}

impl From<RawOpenOrder> for OpenOrder {
    fn from(RawOpenOrder { coin, oid }: RawOpenOrder) -> Self {
        Self::new(coin, oid)
    }
}
