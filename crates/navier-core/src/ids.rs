//! Identity newtypes. These are deliberately distinct types, not interchangeable
//! integers: mixing an [`AssetId`] with an [`Oid`], or a [`Cloid`] with an [`Oid`],
//! is a class of bug deleted at compile time (CONVENTIONS §1).

/// Identifies a tradable market. On Hyperliquid this equals the position of the asset
/// in the `meta` universe (BTC = 0 on mainnet) and is the order-wire `a` field. Per-
/// instrument params and strategy enablement are keyed by `AssetId` (ADR-0005).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetId(pub u32);

/// Client order id — a 128-bit, navier-assigned identifier. The OMS keys believed
/// resting state by `Cloid`/[`Oid`] and `cancelByCloid` cancels by it (see `docs/OMS.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cloid(pub u128);

/// Venue-assigned order id. Authoritative once the venue acknowledges an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Oid(pub u64);

/// Tags the strategy that originated a `QuoteIntent`, so the Allocator can net,
/// weight, and attribute per strategy (see `docs/strategy/ALLOCATOR.md`). The concrete
/// strategy families (MM/CARRY/PREDICTION) assign their own stable ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StrategyId(pub u16);
