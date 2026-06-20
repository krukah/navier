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
