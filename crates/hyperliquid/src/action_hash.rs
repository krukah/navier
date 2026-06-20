//! The L1 action hash — the keccak preimage the phantom-agent signature commits to.

use alloy_primitives::{Address, B256, keccak256};
use serde::Serialize;

use crate::sign_error::SignError;

/// Compute the L1 `action_hash` (HYPERLIQUID §4.1):
///
/// ```text
/// keccak256( msgpack(action) ++ nonce_be8 ++ vault_byte ++ expires_after_bytes )
/// ```
///
/// `vault_byte` is `0x00` with no vault, else `0x01` ++ the 20 address bytes;
/// `expires_after_bytes` is empty when absent, else `0x00` ++ the ms big-endian. The action is
/// msgpacked with every struct as a **named map** in declaration order (`with_struct_map`) so the
/// preimage matches the SDK byte-for-byte — proven by the `signing_golden` vectors.
pub fn action_hash(
    action: &impl Serialize,
    nonce: u64,
    vault: Option<Address>,
    expires_after: Option<u64>,
) -> Result<B256, SignError> {
    let mut data = Vec::with_capacity(64);
    {
        let mut ser = rmp_serde::Serializer::new(&mut data).with_struct_map();
        action.serialize(&mut ser).map_err(SignError::msgpack)?;
    }
    data.extend_from_slice(&nonce.to_be_bytes());
    match vault {
        None => data.push(0x00),
        Some(addr) => {
            data.push(0x01);
            data.extend_from_slice(addr.as_slice());
        }
    }
    if let Some(expires) = expires_after {
        data.push(0x00);
        data.extend_from_slice(&expires.to_be_bytes());
    }
    Ok(keccak256(&data))
}
