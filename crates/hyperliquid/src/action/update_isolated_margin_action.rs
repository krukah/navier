//! The `updateIsolatedMargin` action — add/remove margin on an isolated position (HYPERLIQUID §12.4).

use serde::Serialize;

/// An `updateIsolatedMargin` action: `{type:"updateIsolatedMargin", asset, isBuy, ntli}`. `ntli` is
/// the signed USD amount scaled by `1e6` (positive adds margin, negative removes). `isBuy` tracks
/// the position side per the SDK (always `true` in its helper). Field order is signature-critical —
/// it matches the Python SDK's `update_isolated_margin` dict exactly (verified by golden vector).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UpdateIsolatedMarginAction {
    #[serde(rename = "type")]
    kind: &'static str,
    asset: u32,
    #[serde(rename = "isBuy")]
    is_buy: bool,
    ntli: i64,
}

impl UpdateIsolatedMarginAction {
    /// Adjust isolated margin on `asset` by `ntli` (USD × 1e6; positive adds, negative removes).
    #[must_use]
    pub fn new(asset: u32, is_buy: bool, ntli: i64) -> Self {
        Self {
            kind: "updateIsolatedMargin",
            asset,
            is_buy,
            ntli,
        }
    }
}
