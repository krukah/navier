//! The inner `subscription` object of a per-coin WS subscribe message (HYPERLIQUID §2.1).

use serde::Serialize;

use crate::ws::Subscribe;

/// The inner object of a per-coin market-data subscribe.
#[derive(Serialize)]
pub(crate) struct Subscription<'wire> {
    #[serde(rename = "type")]
    kind: &'wire str,
    coin: &'wire str,
}

impl<'wire> Subscription<'wire> {
    fn message(kind: &'wire str, coin: &'wire str) -> String {
        Subscribe::message(Self { kind, coin })
    }

    /// Subscribe to full-resolution L2 depth for `coin`.
    pub(crate) fn l2book(coin: &str) -> String {
        Subscription::message("l2Book", coin)
    }

    /// Subscribe to best-bid/offer updates for `coin`.
    pub(crate) fn bbo(coin: &str) -> String {
        Subscription::message("bbo", coin)
    }

    /// Subscribe to public trade prints for `coin`.
    pub(crate) fn trades(coin: &str) -> String {
        Subscription::message("trades", coin)
    }

    /// Subscribe to the perp asset context (funding/oracle/mark) for `coin`.
    pub(crate) fn asset_ctx(coin: &str) -> String {
        Subscription::message("activeAssetCtx", coin)
    }
}
