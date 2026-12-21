//! One 32-byte ABI word, for hand-assembled EIP712 `hashStruct` preimages.

use alloy_primitives::Address;

/// A 32-byte ABI word: the value big-endian and right-aligned.
pub(crate) struct AbiWord([u8; 32]);

impl AbiWord {
    /// A `uint` word.
    pub(crate) fn uint(value: u64) -> Self {
        let mut word = [0u8; 32];
        word[24..].copy_from_slice(&value.to_be_bytes());
        Self(word)
    }

    /// An `address` word: the 20 address bytes right-aligned.
    pub(crate) fn address(address: Address) -> Self {
        let mut word = [0u8; 32];
        word[12..].copy_from_slice(address.as_slice());
        Self(word)
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        let Self(word) = self;
        word
    }
}
