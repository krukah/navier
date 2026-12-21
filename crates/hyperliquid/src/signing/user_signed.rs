//! The user-signed EIP712 scheme (HYPERLIQUID §4.2) — master-key actions, no action hash.

use alloy_primitives::{Address, B256, keccak256};

use crate::{AbiWord, MasterWallet};

/// `signatureChainId` `0x66eee` = 421614 (Arbitrum Sepolia) — the user-signed domain `chainId` for
/// every action. **Verified against the live SDK**; the `42161` some docs show is stale.
pub(crate) const SIGNATURE_CHAIN_ID: u64 = 0x6_6eee;

/// The `signatureChainId` wire string carried in the action JSON.
pub(crate) const SIGNATURE_CHAIN_ID_HEX: &str = "0x66eee";

impl MasterWallet {
    /// `keccak(0x1901 ++ domainSeparator ++ structHash)` under the fixed `HyperliquidSignTransaction`
    /// domain. Built by hand because the primary type names carry a colon
    /// (`HyperliquidTransaction:ApproveAgent`), which `alloy`'s `sol!` cannot express.
    pub(crate) fn user_signed_digest(struct_hash: B256) -> B256 {
        let mut buf = Vec::with_capacity(66);
        buf.extend_from_slice(&[0x19, 0x01]);
        buf.extend_from_slice(Self::domain_separator().as_slice());
        buf.extend_from_slice(struct_hash.as_slice());
        keccak256(buf)
    }

    fn domain_separator() -> B256 {
        let mut buf = Vec::with_capacity(160);
        buf.extend_from_slice(
            keccak256(b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)").as_slice(),
        );
        buf.extend_from_slice(keccak256(b"HyperliquidSignTransaction").as_slice());
        buf.extend_from_slice(keccak256(b"1").as_slice());
        buf.extend_from_slice(AbiWord::uint(SIGNATURE_CHAIN_ID).as_bytes());
        buf.extend_from_slice(AbiWord::address(Address::ZERO).as_bytes());
        keccak256(buf)
    }
}
