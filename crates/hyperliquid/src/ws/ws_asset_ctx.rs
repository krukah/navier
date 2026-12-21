//! `activeAssetCtx` frame: a coin plus its perp [`WsCtx`]. The single channel delivering
//! mark, oracle, and funding together (HYPERLIQUID §2.4).

use serde::Deserialize;

use crate::ws::WsCtx;

/// `activeAssetCtx` frame.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WsAssetCtx {
    /// Coin symbol.
    pub coin: String,
    /// Perp context (funding, oracle, mark, ...).
    pub ctx: WsCtx,
}

impl WsAssetCtx {
    #[must_use]
    pub const fn ctx(&self) -> &WsCtx {
        &self.ctx
    }
}
