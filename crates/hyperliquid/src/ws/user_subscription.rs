//! The inner object for a **per-address** user-channel subscribe (HYPERLIQUID §3).

use serde::Serialize;

/// The inner object for a **per-address** user-channel subscribe (`orderUpdates`/`userFills`,
/// HYPERLIQUID §3): keyed by `user` (our address), not `coin`.
#[derive(Serialize)]
pub(crate) struct UserSubscription<'a> {
    #[serde(rename = "type")]
    pub(crate) kind: &'a str,
    pub(crate) user: &'a str,
}
