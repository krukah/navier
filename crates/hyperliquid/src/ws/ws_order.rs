//! `orderUpdates` frame element (HYPERLIQUID §3.1): one own-order state change.

use serde::Deserialize;

use crate::ws::WsBasicOrder;

/// One `orderUpdates` entry: the [`WsBasicOrder`] plus its new `status` (`open`/`filled`/`canceled`/
/// `rejected`/…). navier learns the `oid` for a `cloid` from this loopback; the full `status` value
/// set is unverified against the live SDK, so it is handled defensively (unknown ≠ panic).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WsOrder {
    /// The order this update refers to.
    pub order: WsBasicOrder,
    /// The new order status.
    pub status: String,
}
