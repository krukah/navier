//! The master (funded) wallet — signs user-signed actions like `approveAgent` (HYPERLIQUID §4.2).

use alloy_primitives::Address;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;

use crate::ApproveAgent;
use crate::ApproveAgentRequest;
use crate::Network;
use crate::SignError;
use crate::Signature;

/// The funded master wallet. It signs **user-signed** actions (HYPERLIQUID §4.2) — chiefly
/// `approveAgent`, authorizing an [`AgentWallet`](crate::AgentWallet) that can trade but never
/// withdraw. The one place the master key is touched; operator-run, never on the hot path.
pub struct MasterWallet {
    signer: PrivateKeySigner,
    network: Network,
}

impl MasterWallet {
    /// Build from a 0x-prefixed 32-byte hex master key and the target network.
    pub fn from_hex(key: &str, network: Network) -> Result<Self, SignError> {
        let signer: PrivateKeySigner = key.parse()?;
        Ok(Self { signer, network })
    }

    /// The master address (info queries use this; the agent cannot be queried — §4.3).
    #[must_use]
    pub fn address(&self) -> Address {
        self.signer.address()
    }

    /// Sign an `approveAgent` for `agent` (named `name`, empty if unnamed) at `nonce` (wall ms).
    pub fn approve_agent(
        &self,
        agent: Address,
        name: &str,
        nonce: u64,
    ) -> Result<(ApproveAgent, Signature), SignError> {
        let action = ApproveAgent::new(self.network(), agent, name, nonce);
        let digest = Self::user_signed_digest(action.hash_struct());
        let signed = self.signer().sign_hash_sync(&digest)?;
        let signature = Signature::new(signed.r(), signed.s(), 27 + u8::from(signed.v()));
        Ok((action, signature))
    }

    /// As [`approve_agent`](Self::approve_agent), bundled as the `/exchange` request body.
    pub fn approve_agent_request(
        &self,
        agent: Address,
        name: &str,
        nonce: u64,
    ) -> Result<ApproveAgentRequest, SignError> {
        let (action, signature) = self.approve_agent(agent, name, nonce)?;
        Ok(ApproveAgentRequest::new(action, nonce, signature))
    }

    /// As [`approve_agent_request`](Self::approve_agent_request) for an externally generated 0x-hex
    /// agent address, so the agent's private key never touches navier.
    pub fn approve_agent_request_hex(
        &self,
        agent: &str,
        name: &str,
        nonce: u64,
    ) -> Result<ApproveAgentRequest, SignError> {
        let agent = agent.parse()?;
        self.approve_agent_request(agent, name, nonce)
    }

    const fn network(&self) -> Network {
        self.network
    }

    const fn signer(&self) -> &PrivateKeySigner {
        &self.signer
    }
}
