//! The composed, per-instrument resting book.

use crate::book::TargetLevel;
use crate::side::Side;

/// The venue-facing maker book composed per instrument, each side best-first. `strategy` emits it,
/// `risk` gates it, `oms` diffs it. Non-self-crossing by construction: opposing intents are netted
/// at compose time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetBook {
    bids: Vec<TargetLevel>,
    asks: Vec<TargetLevel>,
}

impl TargetBook {
    /// A target book from best-first bid and ask levels.
    #[must_use]
    pub fn new(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>) -> Self {
        Self { bids, asks }
    }

    /// Bid levels, best (highest) first.
    #[must_use]
    pub fn bids(&self) -> &[TargetLevel] {
        &self.bids
    }

    /// Ask levels, best (lowest) first.
    #[must_use]
    pub fn asks(&self) -> &[TargetLevel] {
        &self.asks
    }

    /// Levels on `side`, best first.
    #[must_use]
    pub fn side(&self, side: Side) -> &[TargetLevel] {
        match side {
            Side::Bid => self.bids(),
            Side::Ask => self.asks(),
        }
    }

    /// Whether the book has no levels on either side.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bids().is_empty() && self.asks().is_empty()
    }

    /// Whether the best bid crosses or locks the best ask; `false` for a composed book.
    #[must_use]
    pub fn is_self_crossing(&self) -> bool {
        matches!(
            (self.bids().first(), self.asks().first()),
            (Some(b), Some(a)) if b.price() >= a.price()
        )
    }
}
