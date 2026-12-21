//! The `{tif}` body of a limit order type.

use serde::Serialize;

use crate::Tif;

/// `{tif}` — the limit-order body of [`OrderType`](crate::OrderType).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Limit {
    tif: Tif,
}

impl Limit {
    pub(crate) fn new(tif: Tif) -> Self {
        Self { tif }
    }
}
