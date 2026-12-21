//! In-place L2 reconstruction for one instrument.

use crate::ladder::Ladder;
use base::*;

/// A reconstructed L2 order book for a single instrument. Construct empty, seed with
/// [`Book::apply_snapshot`], then keep current via [`Book::set`] (incremental level
/// updates) or further snapshots. All fair-value accessors return `None` on a degenerate
/// (empty / one-sided) book so callers fall back deterministically.
pub struct Book {
    bids: Ladder,
    asks: Ladder,
}

impl Default for Book {
    fn default() -> Self {
        Self::new()
    }
}

impl Book {
    /// An empty book.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bids: Ladder::new(Side::Bid),
            asks: Ladder::new(Side::Ask),
        }
    }

    /// Reseed both sides from a full snapshot (the `isSnapshot` seed, or a periodic
    /// refresh). Levels need not be pre-sorted.
    pub fn apply_snapshot(&mut self, bids: &[Level], asks: &[Level]) {
        self.bid_ladder_mut().replace(bids);
        self.ask_ladder_mut().replace(asks);
    }

    /// Refresh top-of-book from a BBO update: drop levels more aggressive than the new best and set
    /// it; a `None` side empties it. The next snapshot re-seeds authoritatively.
    pub fn apply_bbo(&mut self, bid: Option<Level>, ask: Option<Level>) {
        self.bid_ladder_mut().refresh_touch(bid);
        self.ask_ladder_mut().refresh_touch(ask);
    }

    /// Apply one incremental level update to the given side (zero size removes it).
    pub fn set(&mut self, side: Side, level: Level) {
        match side {
            Side::Bid => self.bid_ladder_mut().set(level),
            Side::Ask => self.ask_ladder_mut().set(level),
        }
    }

    /// Drop all levels on both sides.
    pub fn clear(&mut self) {
        self.bid_ladder_mut().clear();
        self.ask_ladder_mut().clear();
    }

    /// Best bid, if any.
    #[must_use]
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.best()
    }

    /// Best ask, if any.
    #[must_use]
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.best()
    }

    /// Bid levels, best first.
    #[must_use]
    pub fn bids(&self) -> &[Level] {
        self.bids.levels()
    }

    /// Ask levels, best first.
    #[must_use]
    pub fn asks(&self) -> &[Level] {
        self.asks.levels()
    }

    const fn bid_ladder(&self) -> &Ladder {
        &self.bids
    }

    const fn bid_ladder_mut(&mut self) -> &mut Ladder {
        &mut self.bids
    }

    const fn ask_ladder(&self) -> &Ladder {
        &self.asks
    }

    const fn ask_ladder_mut(&mut self) -> &mut Ladder {
        &mut self.asks
    }

    /// Cumulative resting size over the top `depth` levels of `side`.
    #[must_use]
    pub fn depth(&self, side: Side, depth: usize) -> Qty {
        match side {
            Side::Bid => self.bid_ladder().cumulative(depth),
            Side::Ask => self.ask_ladder().cumulative(depth),
        }
    }

    /// Mid price `M = (P_bid + P_ask) / 2`. `None` unless both touches exist.
    #[must_use]
    pub fn mid(&self) -> Option<f64> {
        self.touch()
            .map(|(b, a)| f64::midpoint(b.price().as_f64(), a.price().as_f64()))
    }

    /// Spread `S = P_ask - P_bid`. `None` unless both touches exist.
    #[must_use]
    pub fn spread(&self) -> Option<f64> {
        self.touch().map(|(b, a)| a.price().as_f64() - b.price().as_f64())
    }

    /// Best-level imbalance `I = V_bid / (V_bid + V_ask)` in `[0, 1]`; `None` when the touch is
    /// empty or both sizes are zero.
    #[must_use]
    pub fn imbalance(&self) -> Option<f64> {
        self.touch().and_then(|(b, a)| {
            let (vb, va) = (b.qty().as_f64(), a.qty().as_f64());
            (vb + va > 0.0).then(|| vb / (vb + va))
        })
    }

    /// Best-level weighted mid `P_wmid = I·P_ask + (1−I)·P_bid = M + (I−½)·S`, the analytic
    /// baseline for the microprice in `signal`.
    #[must_use]
    pub fn weighted_mid(&self) -> Option<f64> {
        self.touch().and_then(|(b, a)| {
            let (pb, pa) = (b.price().as_f64(), a.price().as_f64());
            let (vb, va) = (b.qty().as_f64(), a.qty().as_f64());
            (vb + va > 0.0).then(|| {
                let i = vb / (vb + va);
                i * pa + (1.0 - i) * pb
            })
        })
    }

    /// Whether the book is crossed (`best_bid >= best_ask`); never expected on a clean feed.
    #[must_use]
    pub fn is_crossed(&self) -> bool {
        matches!(self.touch(), Some((b, a)) if b.price() >= a.price())
    }

    /// Both touches, present only when neither side is empty.
    fn touch(&self) -> Option<(Level, Level)> {
        self.best_bid().zip(self.best_ask())
    }
}
