//! The inner `subscription` object of a WS subscribe message (HYPERLIQUID §2.1).

use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Subscription<'a> {
    #[serde(rename = "type")]
    pub(crate) kind: &'a str,
    pub(crate) coin: &'a str,
}
