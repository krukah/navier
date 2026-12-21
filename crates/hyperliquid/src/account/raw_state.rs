use serde::Deserialize;

use crate::account::{RawAssetPosition, RawMargin};

/// A `clearinghouseState` response body as the venue sends it (decimal strings).
#[derive(Deserialize)]
pub(crate) struct RawState {
    #[serde(rename = "marginSummary")]
    pub(crate) margin_summary: RawMargin,
    pub(crate) withdrawable: String,
    #[serde(rename = "crossMaintenanceMarginUsed", default)]
    pub(crate) cross_maintenance_margin_used: String,
    #[serde(rename = "assetPositions")]
    pub(crate) asset_positions: Vec<RawAssetPosition>,
}
