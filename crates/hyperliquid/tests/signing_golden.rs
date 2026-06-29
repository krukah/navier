//! L1-action signing parity against the Hyperliquid Python SDK — the wire analogue of the
//! `reference_journal` byte-format anchor (ADR-0003). For each golden vector, navier rebuilds the
//! action from typed wire structs, then asserts the same `action_hash` (`connection_id`) and the
//! same mainnet/testnet `{r,s,v}`. A single byte off in msgpack field order, integer width, or
//! the action-hash layout flips the hash and fails here — exactly the silent rejection we cannot
//! afford live. Provenance + refresh: `tests/golden/generate_vectors.py`.

use alloy_primitives::Address;
use hyperliquid::{
    AgentWallet, BatchModifyAction, CancelAction, CancelByCloidAction, L1Action, ModifyTarget,
    Network, OrderAction, OrderWire, ScheduleCancelAction, Tif, UpdateIsolatedMarginAction,
    UpdateLeverageAction, action_hash,
};
use serde::Serialize;

const FIXTURE: &str = include_str!("golden/l1_vectors.json");
const CLOID: &str = "0x00000000000000000000000000000001";

#[derive(serde::Deserialize)]
struct Fixture {
    key: String,
    vectors: Vec<Vector>,
}

#[derive(serde::Deserialize)]
struct Vector {
    name: String,
    nonce: u64,
    vault_address: Option<String>,
    expires_after: Option<u64>,
    connection_id: String,
    mainnet: Sig,
    testnet: Sig,
}

#[derive(serde::Deserialize)]
struct Sig {
    r: String,
    s: String,
    v: u8,
}

/// The `dummy` vector is not a navier action — a bare `{type, num:u64}` exercising the uint64
/// msgpack path. Modeled locally so the typed crate surface stays free of it.
#[derive(Serialize)]
struct Dummy {
    #[serde(rename = "type")]
    kind: &'static str,
    num: u64,
}

#[test]
fn every_vector_matches_the_sdk_byte_for_byte() {
    let fixture: Fixture = serde_json::from_str(FIXTURE).expect("parse fixture");
    for vector in &fixture.vectors {
        match vector.name.as_str() {
            "dummy" => check(
                vector,
                &fixture.key,
                &Dummy {
                    kind: "dummy",
                    num: 100_000_000_000,
                },
            ),
            "order_gtc_eth" => check(
                vector,
                &fixture.key,
                &order(1, true, "100", "100", Tif::Gtc, None),
            ),
            "order_ioc_production" => check(
                vector,
                &fixture.key,
                &order(4, true, "1670.1", "0.0147", Tif::Ioc, None),
            ),
            "order_alo_btc_cloid" => check(
                vector,
                &fixture.key,
                &order(0, true, "50000", "0.001", Tif::Alo, Some(CLOID)),
            ),
            "order_alo_vault" => check(
                vector,
                &fixture.key,
                &order(0, true, "50000", "0.001", Tif::Alo, None),
            ),
            "cancel" => check(
                vector,
                &fixture.key,
                &L1Action::Cancel(CancelAction::new([(0u32, 77u64)])),
            ),
            "cancel_by_cloid" => check(
                vector,
                &fixture.key,
                &L1Action::CancelByCloid(CancelByCloidAction::new([(0u32, CLOID.to_string())])),
            ),
            "batch_modify" => check(
                vector,
                &fixture.key,
                &L1Action::BatchModify(BatchModifyAction::new([(
                    ModifyTarget::Oid(77),
                    wire(0, false, "50001", "0.002", Tif::Alo, Some(CLOID)),
                )])),
            ),
            "batch_modify_cloid" => check(
                vector,
                &fixture.key,
                &L1Action::BatchModify(BatchModifyAction::new([(
                    ModifyTarget::Cloid(CLOID.to_string()),
                    wire(0, false, "50001", "0.002", Tif::Alo, Some(CLOID)),
                )])),
            ),
            "schedule_cancel_none" => check(
                vector,
                &fixture.key,
                &L1Action::ScheduleCancel(ScheduleCancelAction::new(None)),
            ),
            "schedule_cancel_time" => check(
                vector,
                &fixture.key,
                &L1Action::ScheduleCancel(ScheduleCancelAction::new(Some(123_456_789))),
            ),
            "update_leverage" => check(
                vector,
                &fixture.key,
                &L1Action::UpdateLeverage(UpdateLeverageAction::new(0, true, 5)),
            ),
            "update_isolated_margin" => check(
                vector,
                &fixture.key,
                &L1Action::UpdateIsolatedMargin(UpdateIsolatedMarginAction::new(
                    4,
                    true,
                    100_000_000,
                )),
            ),
            other => panic!("unhandled golden vector: {other}"),
        }
    }
}

/// Assert one action reproduces the vector's hash and both networks' signatures.
fn check<T: Serialize>(vector: &Vector, key: &str, action: &T) {
    let vault = vector
        .vault_address
        .as_ref()
        .map(|a| a.parse::<Address>().expect("vault address"));
    let hash = action_hash(action, vector.nonce, vault, vector.expires_after).expect("hash");
    assert_eq!(
        format!("{hash:#x}"),
        vector.connection_id,
        "{} hash",
        vector.name
    );

    for (network, expect) in [
        (Network::Mainnet, &vector.mainnet),
        (Network::Testnet, &vector.testnet),
    ] {
        let wallet = AgentWallet::from_hex(key, network).expect("wallet");
        let sig = wallet
            .sign_l1(action, vector.nonce, vault, vector.expires_after)
            .expect("sign");
        assert_eq!(sig.r_hex(), expect.r, "{} {network:?} r", vector.name);
        assert_eq!(sig.s_hex(), expect.s, "{} {network:?} s", vector.name);
        assert_eq!(sig.v(), expect.v, "{} {network:?} v", vector.name);
    }
}

fn wire(asset: u32, is_buy: bool, px: &str, sz: &str, tif: Tif, cloid: Option<&str>) -> OrderWire {
    OrderWire::new(
        asset,
        is_buy,
        px.to_string(),
        sz.to_string(),
        false,
        tif,
        cloid.map(str::to_string),
    )
}

fn order(asset: u32, is_buy: bool, px: &str, sz: &str, tif: Tif, cloid: Option<&str>) -> L1Action {
    L1Action::Order(OrderAction::new(vec![wire(
        asset, is_buy, px, sz, tif, cloid,
    )]))
}
