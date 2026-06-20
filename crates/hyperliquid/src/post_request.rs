//! The WS `post` envelope that carries an exchange action (HYPERLIQUID §3.3).

use serde::Serialize;

use crate::exchange::ExchangeRequest;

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
    pub fn new(id: u64, action: ExchangeRequest) -> Self {
        Self {
            method: "post",
            id,
            request: PostBody {
                kind: "action",
                payload: action,
            },
        }
    }
}

#[derive(Clone, Debug, Serialize)]
struct PostBody {
    #[serde(rename = "type")]
    kind: &'static str,
    payload: ExchangeRequest,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_wallet::AgentWallet;
    use crate::l1_action::L1Action;
    use crate::network::Network;
    use crate::schedule_cancel_action::ScheduleCancelAction;

    #[test]
    fn wraps_an_action_in_the_post_channel_frame() {
        let key = "0x0123456789012345678901234567890123456789012345678901234567890123";
        let wallet = AgentWallet::from_hex(key, Network::Mainnet).unwrap();
        let action = L1Action::ScheduleCancel(ScheduleCancelAction::new(None));
        let request = ExchangeRequest::sign(&wallet, action, 0, None, None).unwrap();
        let value = serde_json::to_value(PostRequest::new(42, request)).unwrap();
        assert_eq!(value["method"], "post");
        assert_eq!(value["id"], 42);
        assert_eq!(value["request"]["type"], "action");
        assert_eq!(
            value["request"]["payload"]["action"]["type"],
            "scheduleCancel"
        );
    }
}
