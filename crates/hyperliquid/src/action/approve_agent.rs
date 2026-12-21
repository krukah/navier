//! The user-signed `approveAgent` action (HYPERLIQUID §4.2).

use alloy_primitives::{Address, B256, keccak256};
use serde::{Serialize, Serializer};

use crate::Network;
use crate::{AbiWord, SIGNATURE_CHAIN_ID_HEX};

/// A user-signed `approveAgent` action (HYPERLIQUID §4.2): the master authorizes an agent wallet
/// that can sign orders but never withdraw (§4.3). Serializes to the `/exchange` action JSON; the
/// `{r,s,v}` signature rides alongside in the request body. Built and signed by
/// [`MasterWallet`](crate::MasterWallet).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ApproveAgent {
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(rename = "hyperliquidChain")]
    chain: &'static str,
    #[serde(rename = "signatureChainId")]
    signature_chain_id: &'static str,
    #[serde(rename = "agentAddress", serialize_with = "ApproveAgent::lowercase_hex")]
    agent: Address,
    #[serde(rename = "agentName")]
    agent_name: String,
    nonce: u64,
}

impl ApproveAgent {
    /// Build the action approving `agent` (named `name`, empty for an unnamed agent) at `nonce`.
    pub(crate) fn new(network: Network, agent: Address, name: &str, nonce: u64) -> Self {
        Self {
            kind: "approveAgent",
            chain: network.chain(),
            signature_chain_id: SIGNATURE_CHAIN_ID_HEX,
            agent,
            agent_name: name.to_string(),
            nonce,
        }
    }

    /// The EIP712 `hashStruct` for the `HyperliquidTransaction:ApproveAgent` type (HYPERLIQUID
    /// §4.2): `keccak(typeHash ++ keccak(chain) ++ pad(agent) ++ keccak(name) ++ pad(nonce))`.
    pub(crate) fn hash_struct(&self) -> B256 {
        let mut buf = Vec::with_capacity(160);
        buf.extend_from_slice(
            keccak256(
                b"HyperliquidTransaction:ApproveAgent(string hyperliquidChain,address agentAddress,string agentName,uint64 nonce)",
            )
            .as_slice(),
        );
        buf.extend_from_slice(keccak256(self.chain().as_bytes()).as_slice());
        buf.extend_from_slice(AbiWord::address(self.agent()).as_bytes());
        buf.extend_from_slice(keccak256(self.agent_name().as_bytes()).as_slice());
        buf.extend_from_slice(AbiWord::uint(self.nonce()).as_bytes());
        keccak256(buf)
    }

    /// Serialize an address as lowercase 0x-hex (HL wire convention, HYPERLIQUID §4.1).
    fn lowercase_hex<S>(address: &Address, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&format!("{address:#x}"))
    }

    const fn agent(&self) -> Address {
        self.agent
    }

    const fn agent_name(&self) -> &str {
        self.agent_name.as_str()
    }

    const fn chain(&self) -> &'static str {
        self.chain
    }

    const fn nonce(&self) -> u64 {
        self.nonce
    }
}
