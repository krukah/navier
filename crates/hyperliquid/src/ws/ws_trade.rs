//! `trades` frame element (HYPERLIQUID §2): one public print; `side` is the aggressor.

use serde::Deserialize;

/// `trades` frame element: one public print. `side` is the aggressor (`"B"` buy / `"A"`
/// sell). Field set verified against a live testnet `trades` frame; `deny_unknown_fields`
/// turns any new venue field into a loud parse error rather than a silent drop.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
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
    /// Trade hash (`0x`-hex).
    pub hash: String,
    /// Venue trade id.
    pub tid: u64,
    /// `[maker, taker]` (or counterpart) addresses involved in the print.
    pub users: Vec<String>,
}

impl WsTrade {
    #[must_use]
    pub const fn px(&self) -> &str {
        self.px.as_str()
    }

    #[must_use]
    pub const fn side(&self) -> &str {
        self.side.as_str()
    }

    #[must_use]
    pub const fn sz(&self) -> &str {
        self.sz.as_str()
    }
}
