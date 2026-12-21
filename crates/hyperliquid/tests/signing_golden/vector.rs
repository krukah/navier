use alloy_primitives::Address;
use hyperliquid::{AgentWallet, Network};
use serde::Serialize;

use crate::sig::Sig;

/// One golden vector: the signing inputs and the SDK's hash and per-network signatures.
#[derive(serde::Deserialize)]
pub(crate) struct Vector {
    name: String,
    nonce: u64,
    vault_address: Option<String>,
    expires_after: Option<u64>,
    connection_id: String,
    mainnet: Sig,
    testnet: Sig,
}

impl Vector {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Assert `action` reproduces this vector's hash and both networks' signatures.
    pub(crate) fn check<T: Serialize>(&self, key: &str, action: &T) {
        let vault = self
            .vault_address
            .as_ref()
            .map(|a| a.parse::<Address>().expect("vault address"));
        let hash = AgentWallet::action_hash(action, self.nonce, vault, self.expires_after).expect("hash");
        assert_eq!(format!("{hash:#x}"), self.connection_id, "{} hash", self.name);

        for (network, expect) in [(Network::Mainnet, &self.mainnet), (Network::Testnet, &self.testnet)] {
            let wallet = AgentWallet::from_hex(key, network).expect("wallet");
            let sig = wallet
                .sign_l1(action, self.nonce, vault, self.expires_after)
                .expect("sign");
            expect.assert_matches(&sig, &format!("{} {network:?}", self.name));
        }
    }
}
