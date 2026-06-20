//! The user-signed `/exchange` body for `approveAgent` (HYPERLIQUID §4.2), plus its REST submit.

use serde::Serialize;
use venue::VenueError;

use crate::write::ApproveAgent;
use crate::write::Network;
use crate::write::Signature;

/// The `/exchange` request body for a user-signed `approveAgent`: `{action, nonce, signature}` (no
/// `vaultAddress`/`expiresAfter` — those are L1-only, §5). Built by
/// [`MasterWallet::approve_agent_request`](crate::MasterWallet::approve_agent_request);
/// [`submit`](Self::submit) POSTs it to the network's REST `/exchange`. This is the **only** live
/// send path in navier — account setup, operator-run; no order ever ships this way.
#[derive(Debug, Serialize)]
pub struct ApproveAgentRequest {
    action: ApproveAgent,
    nonce: u64,
    signature: Signature,
}

impl ApproveAgentRequest {
    pub(crate) fn new(action: ApproveAgent, nonce: u64, signature: Signature) -> Self {
        Self {
            action,
            nonce,
            signature,
        }
    }

    /// Pretty JSON of the request — for inspection / dry-run before sending.
    pub fn to_pretty_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|e| format!("<unserializable: {e}>"))
    }

    /// POST the request to `network`'s REST `/exchange` and return the venue's response body. The
    /// agent wallet must be approved before any order it signs is accepted (HYPERLIQUID §4.3).
    pub async fn submit(&self, network: Network) -> Result<String, VenueError> {
        let response = reqwest::Client::new()
            .post(format!("{}/exchange", network.rest_url()))
            .json(self)
            .send()
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))?;
        response
            .text()
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use crate::write::{MasterWallet, Network};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    #[test]
    fn body_carries_the_action_nonce_and_golden_signature() {
        let master = MasterWallet::from_hex(KEY, Network::Testnet).unwrap();
        let agent = "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
            .parse()
            .unwrap();
        let request = master
            .approve_agent_request(agent, "navier", 1_700_000_000_000)
            .unwrap();
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["action"]["type"], "approveAgent");
        assert_eq!(
            value["action"]["agentAddress"],
            "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
        );
        assert_eq!(value["nonce"], 1_700_000_000_000_u64);
        // Reuses the user-signed scheme proven byte-for-byte in master_wallet's golden tests.
        assert_eq!(
            value["signature"]["r"],
            "0x12df462ae6c284c47ee55274b8473d355ba55e7b5ce334a040e218ddb82d9c8e"
        );
        assert_eq!(value["signature"]["v"], 28);
    }
}
