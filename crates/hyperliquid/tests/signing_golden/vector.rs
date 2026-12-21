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
    pub(crate) fn check<T>(&self, key: &str, action: &T)
    where
        T: Serialize,
    {
        let vault = self
            .vault_address()
            .as_ref()
            .map(|a| a.parse::<Address>().expect("vault address"));
        let hash = AgentWallet::action_hash(action, self.nonce(), vault, self.expires_after()).expect("hash");
        assert_eq!(format!("{hash:#x}"), self.connection_id(), "{} hash", self.name());

        for (network, expect) in [(Network::Mainnet, self.mainnet()), (Network::Testnet, self.testnet())] {
            let wallet = AgentWallet::from_hex(key, network).expect("wallet");
            let sig = wallet
                .sign_l1(action, self.nonce(), vault, self.expires_after())
                .expect("sign");
            expect.assert_matches(&sig, &format!("{} {network:?}", self.name()));
        }
    }

    const fn connection_id(&self) -> &str {
        self.connection_id.as_str()
    }

    const fn expires_after(&self) -> Option<u64> {
        self.expires_after
    }

    const fn mainnet(&self) -> &Sig {
        &self.mainnet
    }

    const fn nonce(&self) -> u64 {
        self.nonce
    }

    const fn testnet(&self) -> &Sig {
        &self.testnet
    }

    const fn vault_address(&self) -> Option<&String> {
        self.vault_address.as_ref()
    }
}
