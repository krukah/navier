//! The master (funded) wallet — signs user-signed actions like `approveAgent` (HYPERLIQUID §4.2).

use alloy_primitives::Address;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;

use crate::ApproveAgent;
use crate::ApproveAgentRequest;
use crate::Network;
use crate::SignError;
use crate::Signature;
use crate::user_signed_digest;

/// The funded master wallet. It signs **user-signed** actions (the `HyperliquidSignTransaction`
/// scheme, HYPERLIQUID §4.2) — chiefly `approveAgent`, which authorizes an
/// [`AgentWallet`](crate::AgentWallet) that can trade but never withdraw (§4.3). This is the one
/// place the master key is touched; all order signing uses the agent key. Used once, by the
/// operator, to mint an agent — never on the hot path.
pub struct MasterWallet {
    signer: PrivateKeySigner,
    network: Network,
}

impl MasterWallet {
    /// Build from a 0x-prefixed 32-byte hex master key and the target network.
    pub fn from_hex(key: &str, network: Network) -> Result<Self, SignError> {
        let signer: PrivateKeySigner = key.parse().map_err(SignError::parse)?;
        Ok(Self { signer, network })
    }

    /// The master address (info queries use this; the agent cannot be queried — §4.3).
    pub fn address(&self) -> Address {
        self.signer.address()
    }

    /// Build and sign an `approveAgent` action authorizing `agent` (named `name`, empty for an
    /// unnamed agent) at `nonce` (wall ms). Returns the action and its `{r,s,v}`; the `/exchange`
    /// body is `{action, nonce, signature}`.
    pub fn approve_agent(
        &self,
        agent: Address,
        name: &str,
        nonce: u64,
    ) -> Result<(ApproveAgent, Signature), SignError> {
        let action = ApproveAgent::new(self.network, agent, name, nonce);
        let digest = user_signed_digest(action.hash_struct());
        let signed = self
            .signer
            .sign_hash_sync(&digest)
            .map_err(SignError::sign)?;
        let signature = Signature::new(signed.r(), signed.s(), 27 + u8::from(signed.v()));
        Ok((action, signature))
    }

    /// As [`approve_agent`](Self::approve_agent), but bundle the ready `/exchange` request body
    /// (`{action, nonce, signature}`) — for inspection (dry-run) or
    /// [`submit`](ApproveAgentRequest::submit).
    pub fn approve_agent_request(
        &self,
        agent: Address,
        name: &str,
        nonce: u64,
    ) -> Result<ApproveAgentRequest, SignError> {
        let (action, signature) = self.approve_agent(agent, name, nonce)?;
        Ok(ApproveAgentRequest::new(action, nonce, signature))
    }

    /// As [`approve_agent_request`](Self::approve_agent_request), but parse `agent` from a 0x-hex
    /// string — an **externally generated** agent address (e.g. `cast wallet new`), so the agent's
    /// private key never touches navier. The operator approves an address they alone hold the key
    /// for; the bot later runs on that key. Keeps the master the only key this binary sees here.
    pub fn approve_agent_request_hex(
        &self,
        agent: &str,
        name: &str,
        nonce: u64,
    ) -> Result<ApproveAgentRequest, SignError> {
        let agent = agent.parse().map_err(SignError::parse)?;
        self.approve_agent_request(agent, name, nonce)
    }
}
