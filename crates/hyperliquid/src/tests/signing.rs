mod master_wallet {
    use alloy_primitives::Address;

    use crate::{MasterWallet, Network};

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";
    const AGENT: &str = "0x1719884eb866cb12b2287399b15f7db5e7d775ea";

    /// One `hyperliquid-python-sdk` `sign_agent` vector for this key/agent/nonce: network, agent
    /// name, and the expected `r`, `s`, `v`.
    struct Vector(Network, &'static str, &'static str, &'static str, u8);

    impl Vector {
        fn check(self) {
            let Self(network, name, r, s, v) = self;
            let agent: Address = AGENT.parse().unwrap();
            let master = MasterWallet::from_hex(KEY, network).unwrap();
            let (_, sig) = master.approve_agent(agent, name, 1_700_000_000_000).unwrap();
            assert_eq!(sig.r_hex(), r);
            assert_eq!(sig.s_hex(), s);
            assert_eq!(sig.v(), v);
        }
    }

    #[test]
    fn named_agent_matches_the_sdk_on_both_networks() {
        Vector(
            Network::Mainnet,
            "navier",
            "0xe9cafd3793d21ac560e93a9665ed27b2291bd15ce91921de60e4b8c27e884e07",
            "0x1b0eeb5d59e15ff024631b236c6215dcd2f0ad83c3a208cb76a135c649699591",
            28,
        )
        .check();
        Vector(
            Network::Testnet,
            "navier",
            "0x12df462ae6c284c47ee55274b8473d355ba55e7b5ce334a040e218ddb82d9c8e",
            "0x588b8480016b248fa9dd05e4eb53fef01a7f62c1777e5c5a51537dded6800df",
            28,
        )
        .check();
    }

    #[test]
    fn unnamed_agent_matches_the_sdk_on_both_networks() {
        Vector(
            Network::Mainnet,
            "",
            "0x4557e5fccc29a84766d1b69cb06d5e46c8925787ffcf3db0209ebf42e9ecbd04",
            "0x11e9193edd94c7674ae1ad0dfe28968ddb2270d38a3dbe5a2bfab3cca385d3a7",
            28,
        )
        .check();
        Vector(
            Network::Testnet,
            "",
            "0x86fcb2d9e904d58bcc20429ca4a98576093344aec235ab73a87595682479a022",
            "0x1fac7a43a8733be44a4c9b68ab36874d7f31ce19e0ae842f92a5234a9122c762",
            28,
        )
        .check();
    }

    /// The keystore-native path (approve an externally generated agent by 0x-hex) must produce a
    /// byte-identical signed request to the typed path — same action, nonce, and signature.
    #[test]
    fn hex_agent_address_matches_the_typed_path() {
        let master = MasterWallet::from_hex(KEY, Network::Testnet).unwrap();
        let typed = master
            .approve_agent_request(AGENT.parse().unwrap(), "navier", 1_700_000_000_000)
            .unwrap();
        let hex = master
            .approve_agent_request_hex(AGENT, "navier", 1_700_000_000_000)
            .unwrap();
        assert_eq!(typed.to_pretty_json(), hex.to_pretty_json());
    }
}

mod agent_wallet {
    use alloy_signer_local::PrivateKeySigner;

    use crate::AgentWallet;

    #[test]
    fn a_generated_key_round_trips_to_its_address() {
        let (key, address) = AgentWallet::generate_key();
        assert!(key.starts_with("0x") && key.len() == 66, "0x + 32 bytes: {key}");
        let parsed: PrivateKeySigner = key.parse().expect("re-parse generated key");
        assert_eq!(parsed.address(), address, "key must derive the reported address");
    }
}
