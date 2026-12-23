//! The inner object for a **per-address** user-channel subscribe (HYPERLIQUID §3).

use serde::Serialize;

use crate::ws::Subscribe;

/// The inner object for a per-address user-channel subscribe (`orderUpdates`/`userFills`): keyed
/// by `user` (our address), not `coin`.
#[derive(Serialize)]
pub(crate) struct UserSubscription<'wire> {
    #[serde(rename = "type")]
    kind: &'wire str,
    user: &'wire str,
}

impl<'wire> UserSubscription<'wire> {
    fn message(kind: &'wire str, user: &'wire str) -> String {
        Subscribe::message(Self { kind, user })
    }

    /// Subscribe to our own order-state changes (`orderUpdates`) for `user` (HYPERLIQUID §3.1).
    pub(crate) fn order_updates(user: &str) -> String {
        UserSubscription::message("orderUpdates", user)
    }

    /// Subscribe to our own fills (`userFills`) for `user` (HYPERLIQUID §3.2).
    pub(crate) fn user_fills(user: &str) -> String {
        UserSubscription::message("userFills", user)
    }
}
