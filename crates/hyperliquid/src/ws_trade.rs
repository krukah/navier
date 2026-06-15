//! `trades` frame element (HYPERLIQUID §2): one public print; `side` is the aggressor.

use serde::Deserialize;

/// `trades` frame element: one public print. `side` is the aggressor (`"B"` buy / `"A"`
/// sell).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsTrade {
    /// Coin symbol.
    pub coin: String,
    /// Aggressor side, `"B"` or `"A"`.
    pub side: String,
    /// Price, decimal string.
    pub px: String,
    /// Size, decimal string.
    pub sz: String,
    /// Venue-supplied time (ms).
    pub time: u64,
}
