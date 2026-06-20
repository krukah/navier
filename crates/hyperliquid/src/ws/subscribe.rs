//! WS subscription messages. We subscribe at full L2 resolution (no `nSigFigs`) so
//! `book` reconstructs the true book (HYPERLIQUID §2.1).

use serde::Serialize;

use crate::ws::Subscription;
use crate::ws::UserSubscription;

#[derive(Serialize)]
struct Subscribe<'a> {
    method: &'a str,
    subscription: Subscription<'a>,
}

fn subscribe(kind: &str, coin: &str) -> String {
    serde_json::to_string(&Subscribe {
        method: "subscribe",
        subscription: Subscription { kind, coin },
    })
    .expect("subscribe message is always serializable")
}

#[derive(Serialize)]
struct SubscribeUser<'a> {
    method: &'a str,
    subscription: UserSubscription<'a>,
}

fn subscribe_user(kind: &str, user: &str) -> String {
    serde_json::to_string(&SubscribeUser {
        method: "subscribe",
        subscription: UserSubscription { kind, user },
    })
    .expect("subscribe message is always serializable")
}

/// Subscribe to full-resolution L2 depth for `coin`.
pub fn subscribe_l2book(coin: &str) -> String {
    subscribe("l2Book", coin)
}

/// Subscribe to best-bid/offer updates for `coin`.
pub fn subscribe_bbo(coin: &str) -> String {
    subscribe("bbo", coin)
}

/// Subscribe to public trade prints for `coin`.
pub fn subscribe_trades(coin: &str) -> String {
    subscribe("trades", coin)
}

/// Subscribe to the perp asset context (funding/oracle/mark) for `coin`.
pub fn subscribe_asset_ctx(coin: &str) -> String {
    subscribe("activeAssetCtx", coin)
}

/// Subscribe to our own order-state changes (`orderUpdates`) for `user` (HYPERLIQUID §3.1).
pub fn subscribe_order_updates(user: &str) -> String {
    subscribe_user("orderUpdates", user)
}

/// Subscribe to our own fills (`userFills`) for `user` (HYPERLIQUID §3.2).
pub fn subscribe_user_fills(user: &str) -> String {
    subscribe_user("userFills", user)
}
