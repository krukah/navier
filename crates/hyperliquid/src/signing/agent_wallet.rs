//! The agent (API) wallet — signs every action; never the funded master key (HYPERLIQUID §4.3).

use alloy_primitives::Address;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;
use serde::Serialize;

use crate::Network;
use crate::SignError;
use crate::Signature;

/// An approved agent wallet bound to a [`Network`]. Signs L1 actions via the phantom-agent scheme;
/// per HYPERLIQUID §4.3 an agent can sign but cannot be queried for account data, so it never
/// holds funds. The nonce cursor is threaded in explicitly, not owned here.
pub struct AgentWallet {
    signer: PrivateKeySigner,
    network: Network,
}

impl AgentWallet {
    /// Build from a 0x-prefixed 32-byte hex private key and the target network.
    pub fn from_hex(key: &str, network: Network) -> Result<Self, SignError> {
        let signer: PrivateKeySigner = key.parse()?;
        Ok(Self { signer, network })
    }

    /// This agent's address (lowercase hex on the wire).
    #[must_use]
    pub fn address(&self) -> Address {
        self.signer.address()
    }

    /// The network this agent signs for.
    #[must_use]
    pub fn network(&self) -> Network {
        self.network
    }

    /// Sign an L1 action: action hash (§4.1) → phantom-agent EIP712 digest → secp256k1 `{r,s,v}`.
    /// `action` is any wire action (`L1Action` or a single action struct); `vault` is set only
    /// when acting on a sub-account/vault, `expires_after` only when arming `expiresAfter`.
    pub fn sign_l1(
        &self,
        action: &impl Serialize,
        nonce: u64,
        vault: Option<Address>,
        expires_after: Option<u64>,
    ) -> Result<Signature, SignError> {
        let hash = Self::action_hash(action, nonce, vault, expires_after)?;
        let digest = self.network().phantom_agent_digest(hash);
        let sig = self.signer().sign_hash_sync(&digest)?;
        Ok(Signature::new(sig.r(), sig.s(), 27 + u8::from(sig.v())))
    }

    /// Mint a fresh agent key: the secret key hex the operator stores, and the address
    /// `approveAgent` authorizes. Agent addresses must not be reused (HYPERLIQUID §4.3).
    #[must_use]
    pub fn generate_key() -> (String, Address) {
        let signer = PrivateKeySigner::random();
        (format!("{:#x}", signer.to_bytes()), signer.address())
    }

    const fn signer(&self) -> &PrivateKeySigner {
        &self.signer
    }
}
