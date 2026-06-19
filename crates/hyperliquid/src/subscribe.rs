//! WS subscription messages. We subscribe at full L2 resolution (no `nSigFigs`) so
//! `book` reconstructs the true book (HYPERLIQUID §2.1).

use serde::Serialize;

use crate::subscription::Subscription;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l2book_subscription_matches_the_wire_envelope() {
        assert_eq!(
            subscribe_l2book("BTC"),
            r#"{"method":"subscribe","subscription":{"type":"l2Book","coin":"BTC"}}"#
        );
    }

    #[test]
    fn channels_carry_their_type_and_coin() {
        assert!(subscribe_bbo("ETH").contains(r#""type":"bbo""#));
        assert!(subscribe_trades("SOL").contains(r#""coin":"SOL""#));
    }
}
