//! Identity newtypes. These are deliberately distinct types, not interchangeable
//! integers: mixing an [`AssetId`] with an [`Oid`], or a [`Cloid`] with an [`Oid`], is a
//! class of bug deleted at compile time (CONVENTIONS §1).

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

/// Client order id — a 128-bit, navier-assigned identifier. The OMS keys believed
/// resting state by `Cloid`/[`Oid`] and `cancelByCloid` cancels by it (see `docs/OMS.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cloid(u128);

impl Cloid {
    /// Wrap a raw 128-bit client order id.
    pub const fn new(raw: u128) -> Self {
        Self(raw)
    }

    /// The raw 128-bit value.
    pub const fn get(self) -> u128 {
        self.0
    }
}

/// Venue-assigned order id. Authoritative once the venue acknowledges an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Oid(u64);

impl Oid {
    /// Wrap a raw venue order id.
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The raw venue order id.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Tags the strategy that originated a `QuoteIntent`, so the Allocator can net, weight,
/// and attribute per strategy (see `docs/strategy/ALLOCATOR.md`). The concrete strategy
/// families (MM/CARRY/PREDICTION) assign their own stable ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StrategyId(u16);

impl StrategyId {
    /// Wrap a raw strategy id.
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    /// The raw strategy id.
    pub const fn get(self) -> u16 {
        self.0
    }
}
