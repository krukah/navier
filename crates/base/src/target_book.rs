//! The composed, per-instrument resting book.

use crate::side::Side;
use crate::target_level::TargetLevel;

/// The one venue-facing target book composed per instrument: a single set of maker-only
/// quotes, bids and asks each best-first. Shared `base` vocabulary — the Allocator emits it
/// (`strategy`), the gate clamps/scales/vetoes it (`risk`), the OMS diffs it (`oms`); those
/// crates share only `base`. **Non-self-crossing by construction** (opposing intents are
/// netted at compose time), so the best bid is always strictly below the best ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetBook {
    bids: Vec<TargetLevel>,
    asks: Vec<TargetLevel>,
}

impl TargetBook {
    /// A target book from bid levels (best-first, descending price) and ask levels
    /// (best-first, ascending price).
    pub fn new(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>) -> Self {
        Self { bids, asks }
    }

    /// Bid levels, best (highest) first.
    pub fn bids(&self) -> &[TargetLevel] {
        &self.bids
    }

    /// Ask levels, best (lowest) first.
    pub fn asks(&self) -> &[TargetLevel] {
        &self.asks
    }

    /// Levels on `side`, best first.
    pub fn side(&self, side: Side) -> &[TargetLevel] {
        match side {
            Side::Bid => self.bids(),
            Side::Ask => self.asks(),
        }
    }

    /// Whether the book has no levels on either side.
    pub fn is_empty(&self) -> bool {
        self.bids().is_empty() && self.asks().is_empty()
    }

    /// Whether the best bid crosses or locks the best ask — always `false` for a composed
    /// book; exposed so tests, risk, and the OMS can assert the self-trade invariant.
    pub fn is_self_crossing(&self) -> bool {
        matches!(
            (self.bids().first(), self.asks().first()),
            (Some(b), Some(a)) if b.price() >= a.price()
        )
    }
}
