//! L1-action signing parity against the Hyperliquid Python SDK. For each golden vector, navier
//! rebuilds the action from typed wire structs and asserts the same `action_hash` and mainnet/testnet
//! `{r,s,v}`. One byte off in msgpack field order, integer width, or hash layout fails here — the
//! silent live rejection we cannot afford. Provenance + refresh: `tests/golden/generate_vectors.py`.

#[path = "signing_golden/dummy.rs"]
mod dummy;
#[path = "signing_golden/fixture.rs"]
mod fixture;
#[path = "signing_golden/sig.rs"]
mod sig;
#[path = "signing_golden/vector.rs"]
mod vector;

use fixture::Fixture;

#[test]
fn every_vector_matches_the_sdk_byte_for_byte() {
    Fixture::load().check();
}
