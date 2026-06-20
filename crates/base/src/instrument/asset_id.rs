//! The market-identity newtype. Deliberately distinct from other id integers: mixing an
//! [`AssetId`] with an `Oid` is a class of bug deleted at compile time (CONVENTIONS §1).

/// Identifies a tradable market. On Hyperliquid this equals the position of the asset in
/// the `meta` universe (BTC = 0 on mainnet) and is the order-wire `a` field. Per-
/// instrument params and strategy enablement are keyed by `AssetId` (ADR-0005).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetId(u32);

impl AssetId {
    /// Wrap a venue asset index.
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The venue asset index / order-wire `a` field.
    pub const fn index(self) -> u32 {
        self.0
    }
}
