//! `l2Book` frame (HYPERLIQUID §2): `levels` is `[bids, asks]`, each best-first.

use serde::Deserialize;

use crate::ws::WsLevel;

/// `l2Book` frame: `levels` is a two-element array `[bids, asks]`, each best-first.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WsBook {
    /// Coin symbol.
    pub coin: String,
    /// Venue-supplied time (ms).
    pub time: u64,
    /// `[bids, asks]`.
    pub levels: [Vec<WsLevel>; 2],
}

impl WsBook {
    #[must_use]
    pub const fn levels(&self) -> &[Vec<WsLevel>; 2] {
        &self.levels
    }
}
