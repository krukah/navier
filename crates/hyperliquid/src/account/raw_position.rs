use serde::Deserialize;

use crate::account::RawLeverage;

/// One open position as `clearinghouseState` sends it (decimal strings).
#[derive(Deserialize)]
pub(crate) struct RawPosition {
    pub(crate) coin: String,
    pub(crate) szi: String,
    #[serde(rename = "unrealizedPnl")]
    pub(crate) unrealized_pnl: String,
    #[serde(rename = "entryPx", default)]
    pub(crate) entry_px: String,
    #[serde(rename = "positionValue", default)]
    pub(crate) position_value: String,
    #[serde(rename = "liquidationPx", default)]
    pub(crate) liquidation_px: Option<String>,
    #[serde(default)]
    pub(crate) leverage: RawLeverage,
    #[serde(rename = "maxLeverage", default)]
    pub(crate) max_leverage: f64,
}
