//! The basic order inside an `orderUpdates` frame (HYPERLIQUID §3.1).

use serde::Deserialize;

/// The order an `orderUpdates` entry refers to. navier keys believed resting state by `cloid` and
/// learns the venue `oid` here (the oid-discovery loopback, OMS §6). The venue sends more fields
/// (limitPx, sz, origSz, timestamp, …) that serde drops.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsBasicOrder {
    /// Coin symbol.
    pub coin: String,
    /// Venue order id.
    pub oid: u64,
    /// Our client order id (`0x`-hex), present for navier-placed orders.
    #[serde(default)]
    pub cloid: Option<String>,
}
