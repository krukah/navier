//! The EIP-712 phantom-agent digest the L1 signature is taken over (HYPERLIQUID §4.1).

use alloy_primitives::{Address, B256};
use alloy_sol_types::{SolStruct, eip712_domain, sol};

use crate::network::Network;

sol! {
    /// EIP-712 typed-data `Agent` = `[{source:string},{connectionId:bytes32}]`.
    struct Agent {
        string source;
        bytes32 connectionId;
    }
}

/// The EIP-712 signing hash over the phantom agent `{source, connectionId: action_hash}` under the
/// fixed `Exchange` domain (`version:"1", chainId:1337, verifyingContract:0x0`). `source` is the
/// network byte (`"a"`/`"b"`); the returned 32 bytes are exactly what the agent key signs.
pub(crate) fn phantom_agent_digest(action_hash: B256, network: Network) -> B256 {
    let domain = eip712_domain! {
        name: "Exchange",
        version: "1",
        chain_id: 1337_u64,
        verifying_contract: Address::ZERO,
    };
    let agent = Agent {
        source: network.source().to_string(),
        connectionId: action_hash,
    };
    agent.eip712_signing_hash(&domain)
}
