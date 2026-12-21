//! The signed `/exchange` request body (HYPERLIQUID §5).

use alloy_primitives::Address;
use base::Cloid;
use serde::Serialize;
use venue::VenueError;

use crate::AgentWallet;
use crate::L1Action;
use crate::Network;
use crate::SignError;
use crate::Signature;

/// A signed exchange action ready for the wire (HYPERLIQUID §5): the action, its nonce, the
/// `{r,s,v}` signature, and the optional `vaultAddress`/`expiresAfter`. Serializes to the JSON the
/// `/exchange` endpoint takes — and the WS `post` payload wraps (`post_request`). Built once on the
/// control plane; the engine never constructs wire JSON.
#[derive(Clone, Debug, Serialize)]
pub struct ExchangeRequest {
    action: L1Action,
    nonce: u64,
    signature: Signature,
    #[serde(rename = "vaultAddress", skip_serializing_if = "Option::is_none")]
    vault_address: Option<String>,
    #[serde(rename = "expiresAfter", skip_serializing_if = "Option::is_none")]
    expires_after: Option<u64>,
    /// The cloids this action places/modifies, in wire order — carried (not serialized) so a
    /// per-order venue rejection can be correlated back to the cloid it refused (OMS reconcile).
    #[serde(skip)]
    cloids: Vec<Cloid>,
}

impl ExchangeRequest {
    /// Sign `action` with `wallet` at `nonce` and bundle the wire request. `vault` mirrors the
    /// action-hash vault byte (and is sent lowercase-hex); `expires_after` arms `expiresAfter` —
    /// omit it unless deliberate, since a stale fire costs 5× the rate limit (HYPERLIQUID §5).
    /// `cloids` are the action's order cloids in wire order (empty for cancels/scheduleCancel).
    pub fn sign(
        wallet: &AgentWallet,
        action: L1Action,
        nonce: u64,
        vault: Option<Address>,
        expires_after: Option<u64>,
        cloids: Vec<Cloid>,
    ) -> Result<Self, SignError> {
        let signature = wallet.sign_l1(&action, nonce, vault, expires_after)?;
        Ok(Self {
            action,
            nonce,
            signature,
            vault_address: vault.map(|a| format!("{a:#x}")),
            expires_after,
            cloids,
        })
    }

    /// The signing nonce (also the wire `nonce`).
    #[must_use]
    pub fn nonce(&self) -> u64 {
        self.nonce
    }

    /// The cloids of the orders this request places/modifies, in wire order — for mapping a per-order
    /// rejection in the post response back to the order it refused (the OMS reconcile path).
    #[must_use]
    pub fn cloids(&self) -> &[Cloid] {
        &self.cloids
    }

    /// POST to `network`'s REST `/exchange` and return the venue's response body.
    pub async fn submit(&self, network: Network) -> Result<String, VenueError> {
        let response = reqwest::Client::new()
            .post(format!("{}/exchange", network.rest_url()))
            .json(self)
            .send()
            .await
            .map_err(|e| VenueError::Transport(e.into()))?;
        response.text().await.map_err(|e| VenueError::Transport(e.into()))
    }
}
