//! The user-signed EIP-712 scheme (HYPERLIQUID §4.2) — master-key actions, no action hash.

use alloy_primitives::{Address, B256, keccak256};

/// `signatureChainId` `0x66eee` = 421614 (Arbitrum Sepolia) — the user-signed domain `chainId` for
/// every action. **Verified against the live SDK**; the `42161` some docs show is stale.
pub(crate) const SIGNATURE_CHAIN_ID: u64 = 0x6_6eee;

/// The `signatureChainId` wire string carried in the action JSON.
pub(crate) const SIGNATURE_CHAIN_ID_HEX: &str = "0x66eee";

/// The EIP-712 signing hash for a user-signed action: `keccak(0x1901 ++ domainSeparator ++
/// structHash)` under the fixed `HyperliquidSignTransaction` domain (version `"1"`, chainId 421614,
/// verifyingContract `0x0`). `struct_hash` is the action's `hashStruct` (HYPERLIQUID §4.2). Computed
/// by hand because the primary type names carry a colon (`HyperliquidTransaction:ApproveAgent`),
/// which `alloy`'s `sol!` cannot express; proven against the SDK by the `MasterWallet` vectors.
pub(crate) fn user_signed_digest(struct_hash: B256) -> B256 {
    let mut buf = Vec::with_capacity(66);
    buf.extend_from_slice(&[0x19, 0x01]);
    buf.extend_from_slice(domain_separator().as_slice());
    buf.extend_from_slice(struct_hash.as_slice());
    keccak256(buf)
}

fn domain_separator() -> B256 {
    let mut buf = Vec::with_capacity(160);
    buf.extend_from_slice(
        keccak256(
            b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)",
        )
        .as_slice(),
    );
    buf.extend_from_slice(keccak256(b"HyperliquidSignTransaction").as_slice());
    buf.extend_from_slice(keccak256(b"1").as_slice());
    buf.extend_from_slice(&word_u64(SIGNATURE_CHAIN_ID));
    buf.extend_from_slice(&word_address(Address::ZERO));
    keccak256(buf)
}

/// A `uint` ABI word — the value 32-byte big-endian (right-aligned).
pub(crate) fn word_u64(value: u64) -> [u8; 32] {
    let mut word = [0u8; 32];
    word[24..].copy_from_slice(&value.to_be_bytes());
    word
}

/// An `address` ABI word — the 20 address bytes right-aligned in 32.
pub(crate) fn word_address(address: Address) -> [u8; 32] {
    let mut word = [0u8; 32];
    word[12..].copy_from_slice(address.as_slice());
    word
}
