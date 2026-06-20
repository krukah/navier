//! `userFills` frame element (HYPERLIQUID §3.2): one of our own fills.

use serde::Deserialize;

/// One own fill from the `userFills` channel. navier always quotes with a `cloid` (CLAUDE §5.4),
/// so our fills carry it back; `side` is the resting side (`"B"`/`"A"`). The venue sends many more
/// fields (fee, pnl, dir, …) that serde drops. **TODO-VERIFY** the exact field set and `cloid`
/// presence against a live `userFills` frame.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsFill {
    /// Coin symbol.
    pub coin: String,
    /// Fill price, decimal string.
    pub px: String,
    /// Fill size, decimal string.
    pub sz: String,
    /// Resting side, `"B"` or `"A"`.
    pub side: String,
    /// Venue order id.
    pub oid: u64,
    /// Our client order id (`0x`-hex), present for navier-placed orders.
    #[serde(default)]
    pub cloid: Option<String>,
    /// Venue-supplied time (ms).
    pub time: u64,
}
