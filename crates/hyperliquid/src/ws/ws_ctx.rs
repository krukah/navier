//! The `ctx` body of an `activeAssetCtx` frame — the perp context carrying mark, oracle, and
//! funding together (HYPERLIQUID §2.4), plus the day volume/OI/impact telemetry the venue ships
//! alongside. Prices/rates are decimal strings on the wire; only mark/oracle/funding are
//! normalized in [`crate::normalize`] today — the rest are captured so the frame round-trips under
//! `deny_unknown_fields`. Field set verified against a live testnet `activeAssetCtx` frame.

use serde::Deserialize;

/// Perp asset context. `rename_all = "camelCase"` maps the wire's `oraclePx`/`markPx`/… to snake
/// case; `deny_unknown_fields` makes any new venue field a loud parse error, not a silent drop.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WsCtx {
    /// Hourly funding rate, decimal string (may be negative).
    pub funding: String,
    /// Oracle price, decimal string — drives funding.
    pub oracle_px: String,
    /// Mark price, decimal string — drives margin/liquidation/PnL.
    pub mark_px: String,
    /// Mid price, decimal string.
    pub mid_px: String,
    /// Open interest (base units), decimal string.
    pub open_interest: String,
    /// Premium (mark-vs-oracle), decimal string.
    pub premium: String,
    /// Previous-day price, decimal string.
    pub prev_day_px: String,
    /// 24h base-asset volume, decimal string.
    pub day_base_vlm: String,
    /// 24h notional (USDC) volume, decimal string.
    pub day_ntl_vlm: String,
    /// `[bid, ask]` impact prices, decimal strings.
    pub impact_pxs: Vec<String>,
}
