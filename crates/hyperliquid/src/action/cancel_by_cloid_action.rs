//! The `cancelByCloid` action — cancel by navier's client order id (reconcile-preferred).

use serde::Serialize;

/// A `cancelByCloid` action (HYPERLIQUID §5): `{type:"cancelByCloid", cancels:[{asset, cloid}]}`.
/// Preferred on reconcile — it survives the oid-discovery race on `orderUpdates`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CancelByCloidAction {
    #[serde(rename = "type")]
    kind: &'static str,
    cancels: Vec<CancelByCloid>,
}

impl CancelByCloidAction {
    /// Cancel each `(asset, cloid)` — `cloid` the 0x-prefixed 128-bit hex.
    pub fn new(cancels: impl IntoIterator<Item = (u32, String)>) -> Self {
        Self {
            kind: "cancelByCloid",
            cancels: cancels
                .into_iter()
                .map(|(asset, cloid)| CancelByCloid { asset, cloid })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct CancelByCloid {
    asset: u32,
    cloid: String,
}
