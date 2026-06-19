//! The `ctx` body of an `activeAssetCtx` frame — the perp context carrying mark, oracle,
//! and funding together (HYPERLIQUID §2.4). Prices/rate are decimal strings on the wire;
//! normalized in [`crate::normalize`]. Extra fields (open interest, mid, impact, ...) are
//! ignored for now.

use serde::Deserialize;

/// Perp asset context.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsCtx {
    /// Hourly funding rate, decimal string (may be negative).
    pub funding: String,
    /// Oracle price, decimal string.
    #[serde(rename = "oraclePx")]
    pub oracle_px: String,
    /// Mark price, decimal string.
    #[serde(rename = "markPx")]
    pub mark_px: String,
}
