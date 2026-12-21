//! WS subscription messages. We subscribe at full L2 resolution (no `nSigFigs`) so `book`
//! reconstructs the true book (HYPERLIQUID §2.1).

use serde::Serialize;

/// A `{method: "subscribe", subscription}` message around a channel's `subscription` object.
#[derive(Serialize)]
pub(crate) struct Subscribe<T> {
    method: &'static str,
    subscription: T,
}

impl<T> Subscribe<T>
where
    T: Serialize,
{
    /// The serialized subscribe message for `subscription`.
    pub(crate) fn message(subscription: T) -> String {
        serde_json::to_string(&Self {
            method: "subscribe",
            subscription,
        })
        .expect("subscribe message is always serializable")
    }
}
