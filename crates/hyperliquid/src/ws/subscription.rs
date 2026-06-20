//! The inner `subscription` object of a WS subscribe message (HYPERLIQUID §2.1).

use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Subscription<'a> {
    #[serde(rename = "type")]
    pub(crate) kind: &'a str,
    pub(crate) coin: &'a str,
}

/// The inner object for a **per-address** user-channel subscribe (`orderUpdates`/`userFills`,
/// HYPERLIQUID §3): keyed by `user` (our address), not `coin`.
#[derive(Serialize)]
pub(crate) struct UserSubscription<'a> {
    #[serde(rename = "type")]
    pub(crate) kind: &'a str,
    pub(crate) user: &'a str,
}
