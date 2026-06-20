//! The signed `/exchange` request body (HYPERLIQUID §5).

use alloy_primitives::Address;
use serde::Serialize;

use crate::write::AgentWallet;
use crate::write::L1Action;
use crate::write::SignError;
use crate::write::Signature;

/// A signed exchange action ready for the wire (HYPERLIQUID §5): the action, its nonce, the
/// `{r,s,v}` signature, and the optional `vaultAddress`/`expiresAfter`. Serializes to the JSON the
/// `/exchange` endpoint takes — and the WS `post` payload wraps (`post_request`). Built once on the
/// control plane; the engine never constructs wire JSON (CLAUDE §5.4).
#[derive(Clone, Debug, Serialize)]
pub struct ExchangeRequest {
    action: L1Action,
    nonce: u64,
    signature: Signature,
    #[serde(rename = "vaultAddress", skip_serializing_if = "Option::is_none")]
    vault_address: Option<String>,
    #[serde(rename = "expiresAfter", skip_serializing_if = "Option::is_none")]
    expires_after: Option<u64>,
}

impl ExchangeRequest {
    /// Sign `action` with `wallet` at `nonce` and bundle the wire request. `vault` mirrors the
    /// action-hash vault byte (and is sent lowercase-hex); `expires_after` arms `expiresAfter` —
    /// omit it unless deliberate, since a stale fire costs 5× the rate limit (HYPERLIQUID §5).
    pub fn sign(
        wallet: &AgentWallet,
        action: L1Action,
        nonce: u64,
        vault: Option<Address>,
        expires_after: Option<u64>,
    ) -> Result<Self, SignError> {
        let signature = wallet.sign_l1(&action, nonce, vault, expires_after)?;
        Ok(Self {
            action,
            nonce,
            signature,
            vault_address: vault.map(|a| format!("{a:#x}")),
            expires_after,
        })
    }

    /// The signing nonce (also the wire `nonce`).
    pub fn nonce(&self) -> u64 {
        self.nonce
    }
}
