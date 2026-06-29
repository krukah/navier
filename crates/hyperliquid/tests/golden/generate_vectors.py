#!/usr/bin/env python3
"""Generate L1-action signing golden vectors from the Hyperliquid Python SDK.

The Rust write path (`hyperliquid` crate) is signature-critical: a wrong msgpack
field order, integer width, address casing, or trailing-zero produces a valid-looking
signature the venue rejects. These vectors are the parity oracle — the wire analogue of
the `reference_journal` byte-format anchor (ADR-0003). The Rust `signing_golden` test
rebuilds each action and asserts the same `connection_id` (action hash) and `{r,s,v}`.

Provenance: `hyperliquid-python-sdk` (pip). Re-run to refresh:

    python3 -m venv venv && ./venv/bin/pip install hyperliquid-python-sdk
    ./venv/bin/python generate_vectors.py > l1_vectors.json

The fixed test key is the SDK's own test key; the SDK's committed vectors
(tests/signing_test.py) are reproduced here for `dummy` / `order_gtc` and extended to
the actions navier actually sends (Alo order, cancel, cancelByCloid, batchModify,
scheduleCancel).
"""

import json

import eth_account
from eth_utils import to_hex
from hyperliquid.utils.signing import (
    action_hash,
    float_to_int_for_hashing,
    order_request_to_order_wire,
    order_wires_to_order_action,
    sign_l1_action,
)
from hyperliquid.utils.types import Cloid

KEY = "0x0123456789012345678901234567890123456789012345678901234567890123"
WALLET = eth_account.Account.from_key(KEY)
CLOID = "0x00000000000000000000000000000001"


def order_wire(asset, is_buy, px, sz, reduce_only, tif, cloid=None):
    req = {
        "coin": "X",  # unused: order_request_to_order_wire takes the resolved asset int
        "is_buy": is_buy,
        "sz": sz,
        "limit_px": px,
        "reduce_only": reduce_only,
        "order_type": {"limit": {"tif": tif}},
        "cloid": Cloid.from_str(cloid) if cloid else None,
    }
    return order_request_to_order_wire(req, asset)


def vec(name, action, nonce, vault, expires):
    h = action_hash(action, vault, nonce, expires)
    return {
        "name": name,
        "action": action,
        "nonce": nonce,
        "vault_address": vault,
        "expires_after": expires,
        "connection_id": to_hex(h),
        "mainnet": sign_l1_action(WALLET, action, vault, nonce, expires, True),
        "testnet": sign_l1_action(WALLET, action, vault, nonce, expires, False),
    }


def main():
    vectors = []

    # 1. dummy — SDK test 1 (exercises a bare int field `num` as uint64).
    vectors.append(vec("dummy", {"type": "dummy", "num": float_to_int_for_hashing(1000)}, 0, None, None))

    # 2. order Gtc, asset 1, no cloid — reproduces SDK test_l1_action_signing_order_matches verbatim.
    gtc = order_wires_to_order_action([order_wire(1, True, 100, 100, False, "Gtc")])
    vectors.append(vec("order_gtc_eth", gtc, 0, None, None))

    # 2b. production phantom-agent vector — fractional px/sz + a real ms nonce, action-hash anchor
    #     (SDK test_phantom_agent_creation_matches_production, asset 4, ETH Ioc 0.0147@1670.1).
    prod = order_wires_to_order_action([order_wire(4, True, 1670.1, 0.0147, False, "Ioc")])
    vectors.append(vec("order_ioc_production", prod, 1677777606040, None, None))

    # 3. order Alo, BTC(asset 0), with cloid, realistic px/sz + a real ms nonce.
    alo = order_wires_to_order_action([order_wire(0, True, 50000, 0.001, False, "Alo", CLOID)])
    vectors.append(vec("order_alo_btc_cloid", alo, 1700000000000, None, None))

    # 4. cancel by oid.
    cancel = {"type": "cancel", "cancels": [{"a": 0, "o": 77}]}
    vectors.append(vec("cancel", cancel, 1700000000001, None, None))

    # 5. cancel by cloid (the reconcile-preferred primitive).
    cbc = {"type": "cancelByCloid", "cancels": [{"asset": 0, "cloid": CLOID}]}
    vectors.append(vec("cancel_by_cloid", cbc, 1700000000002, None, None))

    # 6. batchModify by oid — the reconcile-time requote (numeric `oid`).
    modify = {"type": "batchModify", "modifies": [{"oid": 77, "order": order_wire(0, False, 50001, 0.002, False, "Alo", CLOID)}]}
    vectors.append(vec("batch_modify", modify, 1700000000003, None, None))

    # 6b. batchModify by cloid — the live OMS requote path (`oid` field holds the cloid hex string).
    modify_cloid = {"type": "batchModify", "modifies": [{"oid": CLOID, "order": order_wire(0, False, 50001, 0.002, False, "Alo", CLOID)}]}
    vectors.append(vec("batch_modify_cloid", modify_cloid, 1700000000005, None, None))

    # 7/8. scheduleCancel — dead-man's switch, with and without `time`.
    vectors.append(vec("schedule_cancel_none", {"type": "scheduleCancel"}, 0, None, None))
    vectors.append(vec("schedule_cancel_time", {"type": "scheduleCancel", "time": 123456789}, 0, None, None))

    # 9. order Alo on a sub-account/vault — exercises the 0x01++addr20 vault-byte path.
    vault_action = order_wires_to_order_action([order_wire(0, True, 50000, 0.001, False, "Alo")])
    vectors.append(vec("order_alo_vault", vault_action, 1700000000004, "0x1719884eb866cb12b2287399b15f7db5e7d775ea", None))

    # 10. updateLeverage — set BTC (asset 0) to 5x cross (field order: type, asset, isCross, leverage).
    update_leverage = {"type": "updateLeverage", "asset": 0, "isCross": True, "leverage": 5}
    vectors.append(vec("update_leverage", update_leverage, 1700000000006, None, None))

    # 11. updateIsolatedMargin — add $100 (ntli = usd*1e6) to ETH (asset 4) isolated position.
    update_isolated_margin = {"type": "updateIsolatedMargin", "asset": 4, "isBuy": True, "ntli": 100000000}
    vectors.append(vec("update_isolated_margin", update_isolated_margin, 1700000000007, None, None))

    print(json.dumps({"key": KEY, "vectors": vectors}, indent=2))


if __name__ == "__main__":
    main()
