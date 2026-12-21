//! The order `t` field.

use serde::Serialize;

use crate::Limit;
use crate::Tif;

/// The `t` field — only the `{limit:{tif}}` shape navier uses (trigger orders are not quoted).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct OrderType {
    limit: Limit,
}

impl OrderType {
    pub(crate) fn limit(tif: Tif) -> Self {
        Self { limit: Limit::new(tif) }
    }
}
