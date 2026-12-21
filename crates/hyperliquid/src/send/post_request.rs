//! The WS `post` envelope that carries an exchange action (HYPERLIQUID §3.3).

use serde::Serialize;

use crate::ExchangeRequest;
use crate::PostBody;

/// The WS `post` frame: `{method:"post", id, request:{type:"action", payload:<ExchangeRequest>}}`
/// (HYPERLIQUID §3.3). Preferred over REST `/exchange` — it skips the per-action TLS handshake, and
/// up to 100 may be inflight. The `id` correlates the response on the `post` channel.
#[derive(Clone, Debug, Serialize)]
pub struct PostRequest {
    method: &'static str,
    id: u64,
    request: PostBody,
}

impl PostRequest {
    /// Wrap a signed action for the WS `post` channel under correlation `id`.
    #[must_use]
    pub fn new(id: u64, action: ExchangeRequest) -> Self {
        Self {
            method: "post",
            id,
            request: PostBody::action(action),
        }
    }

    /// The serialized `post` frame for `request` under correlation `id`.
    pub(crate) fn frame(id: u64, request: &ExchangeRequest) -> String {
        serde_json::to_string(&Self::new(id, request.clone())).unwrap_or_default()
    }
}
