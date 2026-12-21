//! The strategy-attribution newtype.

/// Tags the strategy that originated a `QuoteIntent`, so the Allocator can net, weight,
/// and attribute per strategy (see `docs/strategy/ALLOCATOR.md`). The concrete strategy
/// families (MM/CARRY/PREDICTION) assign their own stable ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StrategyId(u16);

impl StrategyId {
    /// Wrap a raw strategy id.
    #[must_use]
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    /// The raw strategy id.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}
