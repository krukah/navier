//! The `updateLeverage` action — set an asset's leverage / margin mode (HYPERLIQUID §12.4).

use serde::Serialize;

/// An `updateLeverage` action: `{type:"updateLeverage", asset, isCross, leverage}`. Sets the
/// per-asset max leverage and cross/isolated mode. Field order is signature-critical — it matches
/// the Python SDK's `update_leverage` dict exactly (verified by golden vector).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UpdateLeverageAction {
    #[serde(rename = "type")]
    kind: &'static str,
    asset: u32,
    #[serde(rename = "isCross")]
    is_cross: bool,
    leverage: u32,
}

impl UpdateLeverageAction {
    /// Set `asset`'s leverage to `leverage` in cross (`is_cross`) or isolated mode.
    #[must_use]
    pub fn new(asset: u32, is_cross: bool, leverage: u32) -> Self {
        Self {
            kind: "updateLeverage",
            asset,
            is_cross,
            leverage,
        }
    }
}
