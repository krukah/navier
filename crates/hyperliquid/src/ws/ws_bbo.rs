//! `bbo` frame (HYPERLIQUID §2): `bbo` is `[bid | null, ask | null]`.

use serde::Deserialize;

use crate::ws::WsLevel;

/// `bbo` frame: `bbo` is `[bid | null, ask | null]`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WsBbo {
    /// Coin symbol.
    pub coin: String,
    /// Venue-supplied time (ms).
    pub time: u64,
    /// `[bid, ask]`, either side possibly absent.
    pub bbo: [Option<WsLevel>; 2],
}

impl WsBbo {
    #[must_use]
    pub const fn bbo(&self) -> &[Option<WsLevel>; 2] {
        &self.bbo
    }
}
