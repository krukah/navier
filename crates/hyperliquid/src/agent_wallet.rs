//! The agent (API) wallet — signs every action; never the funded master key (HYPERLIQUID §4.3).

use alloy_primitives::Address;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;
use serde::Serialize;

use crate::action_hash::action_hash;
use crate::network::Network;
use crate::phantom_agent::phantom_agent_digest;
use crate::sign_error::SignError;
use crate::signature::Signature;

/// An approved agent wallet bound to a [`Network`]. Signs L1 actions via the phantom-agent scheme;
/// per HYPERLIQUID §4.3 an agent can sign but cannot be queried for account data, so it never
/// holds funds. The nonce cursor (WP-3) is threaded in explicitly for now, not owned here.
pub struct AgentWallet {
    signer: PrivateKeySigner,
    network: Network,
}

impl AgentWallet {
    /// Build from a 0x-prefixed 32-byte hex private key and the target network.
    pub fn from_hex(key: &str, network: Network) -> Result<Self, SignError> {
        let signer: PrivateKeySigner = key.parse().map_err(SignError::parse)?;
        Ok(Self { signer, network })
    }

    /// This agent's address (lowercase hex on the wire).
    pub fn address(&self) -> Address {
        self.signer.address()
    }

    /// The network this agent signs for.
    pub fn network(&self) -> Network {
        self.network
    }

    /// Sign an L1 action: action hash (§4.1) → phantom-agent EIP-712 digest → secp256k1 `{r,s,v}`.
    /// `action` is any wire action (`L1Action` or a single action struct); `vault` is set only
    /// when acting on a sub-account/vault, `expires_after` only when arming `expiresAfter`.
    pub fn sign_l1(
        &self,
        action: &impl Serialize,
        nonce: u64,
        vault: Option<Address>,
        expires_after: Option<u64>,
    ) -> Result<Signature, SignError> {
        let hash = action_hash(action, nonce, vault, expires_after)?;
        let digest = phantom_agent_digest(hash, self.network);
        let sig = self
            .signer
            .sign_hash_sync(&digest)
            .map_err(SignError::sign)?;
        Ok(Signature::new(sig.r(), sig.s(), 27 + u8::from(sig.v())))
    }
}
