//! The market-identity newtype, distinct from other id integers so mixing an [`AssetId`] with an
//! `Oid` fails to compile.

/// Identifies a tradable market: the asset's position in the venue `meta` universe (BTC = 0 on
/// mainnet) and the order-wire `a` field. Per-instrument params are keyed by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetId(u32);

impl AssetId {
    /// Wrap a venue asset index.
    #[must_use]
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The venue asset index / order-wire `a` field.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}
