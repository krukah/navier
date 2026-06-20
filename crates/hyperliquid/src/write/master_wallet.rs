//! The master (funded) wallet — signs user-signed actions like `approveAgent` (HYPERLIQUID §4.2).

use alloy_primitives::Address;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;

use crate::write::ApproveAgent;
use crate::write::ApproveAgentRequest;
use crate::write::Network;
use crate::write::SignError;
use crate::write::Signature;
use crate::write::user_signed_digest;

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
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn agent() -> Address {
        "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
            .parse()
            .unwrap()
    }

    /// Each case reproduces `hyperliquid-python-sdk`'s `sign_agent` for this key/agent/nonce.
    fn check(network: Network, name: &str, r: &str, s: &str, v: u8) {
        let master = MasterWallet::from_hex(KEY, network).unwrap();
        let (_, sig) = master
            .approve_agent(agent(), name, 1_700_000_000_000)
            .unwrap();
        assert_eq!(sig.r_hex(), r);
        assert_eq!(sig.s_hex(), s);
        assert_eq!(sig.v(), v);
    }

    #[test]
    fn named_agent_matches_the_sdk_on_both_networks() {
        check(
            Network::Mainnet,
            "navier",
            "0xe9cafd3793d21ac560e93a9665ed27b2291bd15ce91921de60e4b8c27e884e07",
            "0x1b0eeb5d59e15ff024631b236c6215dcd2f0ad83c3a208cb76a135c649699591",
            28,
        );
        check(
            Network::Testnet,
            "navier",
            "0x12df462ae6c284c47ee55274b8473d355ba55e7b5ce334a040e218ddb82d9c8e",
            "0x588b8480016b248fa9dd05e4eb53fef01a7f62c1777e5c5a51537dded6800df",
            28,
        );
    }

    #[test]
    fn unnamed_agent_matches_the_sdk_on_both_networks() {
        check(
            Network::Mainnet,
            "",
            "0x4557e5fccc29a84766d1b69cb06d5e46c8925787ffcf3db0209ebf42e9ecbd04",
            "0x11e9193edd94c7674ae1ad0dfe28968ddb2270d38a3dbe5a2bfab3cca385d3a7",
            28,
        );
        check(
            Network::Testnet,
            "",
            "0x86fcb2d9e904d58bcc20429ca4a98576093344aec235ab73a87595682479a022",
            "0x1fac7a43a8733be44a4c9b68ab36874d7f31ce19e0ae842f92a5234a9122c762",
            28,
        );
    }
}
