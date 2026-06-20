//! The agent (API) wallet — signs every action; never the funded master key (HYPERLIQUID §4.3).

use alloy_primitives::Address;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;
use serde::Serialize;

use crate::write::Network;
use crate::write::SignError;
use crate::write::Signature;
use crate::write::action_hash;
use crate::write::phantom_agent_digest;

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

/// Mint a fresh agent wallet: a random secp256k1 key and its address. The returned key hex is the
/// secret the operator stores (the trader signs orders with it); the address is what `approveAgent`
/// authorizes. Agents trade but cannot withdraw, and addresses must not be reused (HYPERLIQUID §4.3).
pub fn generate_agent_key() -> (String, Address) {
    let signer = PrivateKeySigner::random();
    (format!("{:#x}", signer.to_bytes()), signer.address())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_key_round_trips_to_its_address() {
        let (key, address) = generate_agent_key();
        assert!(
            key.starts_with("0x") && key.len() == 66,
            "0x + 32 bytes: {key}"
        );
        let parsed: PrivateKeySigner = key.parse().expect("re-parse generated key");
        assert_eq!(
            parsed.address(),
            address,
            "key must derive the reported address"
        );
    }
}
