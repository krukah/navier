//! In-place L2 reconstruction for one instrument.

use crate::ladder::Ladder;
use base::*;

/// A reconstructed L2 order book for a single instrument. Construct empty, seed with
/// [`Book::apply_snapshot`], then keep current via [`Book::set`] (incremental level
/// updates) or further snapshots. All fair-value accessors return `None` on a degenerate
/// (empty / one-sided) book so callers fall back deterministically (SIGNALS §2.1).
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
    pub fn new() -> Self {
        Self {
            bids: Ladder::new(Side::Bid),
            asks: Ladder::new(Side::Ask),
        }
    }

    /// Reseed both sides from a full snapshot (the `isSnapshot` seed, or a periodic
    /// refresh). Levels need not be pre-sorted.
    pub fn apply_snapshot(&mut self, bids: &[Level], asks: &[Level]) {
        self.bids.replace(bids);
        self.asks.replace(asks);
    }

    /// Refresh top-of-book from a BBO update — the fast touch stream between L2 snapshots.
    /// Drops levels more aggressive than the new best (they were consumed) and sets the
    /// best; a `None` side empties it. The next snapshot re-seeds authoritatively, so a
    /// BBO that disagrees with stale depth is corrected within a tick (HYPERLIQUID §2.2).
    pub fn apply_bbo(&mut self, bid: Option<Level>, ask: Option<Level>) {
        self.bids.refresh_touch(bid);
        self.asks.refresh_touch(ask);
    }

    /// Apply one incremental level update to the given side (zero size removes it).
    pub fn set(&mut self, side: Side, level: Level) {
        match side {
            Side::Bid => self.bids.set(level),
            Side::Ask => self.asks.set(level),
        }
    }

    /// Drop all levels on both sides.
    pub fn clear(&mut self) {
        self.bids.clear();
        self.asks.clear();
    }

    /// Best bid, if any.
    pub fn best_bid(&self) -> Option<Level> {
        self.bids.best()
    }

    /// Best ask, if any.
    pub fn best_ask(&self) -> Option<Level> {
        self.asks.best()
    }

    /// Bid levels, best first.
    pub fn bids(&self) -> &[Level] {
        self.bids.levels()
    }

    /// Ask levels, best first.
    pub fn asks(&self) -> &[Level] {
        self.asks.levels()
    }

    /// Cumulative resting size over the top `depth` levels of `side`.
    pub fn depth(&self, side: Side, depth: usize) -> Qty {
        match side {
            Side::Bid => self.bids.cumulative(depth),
            Side::Ask => self.asks.cumulative(depth),
        }
    }

    /// Mid price `M = (P_bid + P_ask) / 2`. `None` unless both touches exist.
    pub fn mid(&self) -> Option<f64> {
        self.touch()
            .map(|(b, a)| (b.price().as_f64() + a.price().as_f64()) / 2.0)
    }

    /// Spread `S = P_ask - P_bid`. `None` unless both touches exist.
    pub fn spread(&self) -> Option<f64> {
        self.touch()
            .map(|(b, a)| a.price().as_f64() - b.price().as_f64())
    }

    /// Best-level imbalance `I = V_bid / (V_bid + V_ask)` in `[0, 1]`. `None` on an empty
    /// or locked touch (`V_bid + V_ask = 0`) per SIGNALS §2.1.
    pub fn imbalance(&self) -> Option<f64> {
        self.touch().and_then(|(b, a)| {
            let (vb, va) = (b.qty().as_f64(), a.qty().as_f64());
            (vb + va > 0.0).then(|| vb / (vb + va))
        })
    }

    /// Best-level weighted mid `P_wmid = I·P_ask + (1−I)·P_bid` — the exact best-level
    /// identity (SIGNALS §2.2), equal to `M + (I−½)·S`. The analytic anchor baseline; the
    /// estimated microprice lives in `signal`.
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

    /// Whether the book is crossed (`best_bid >= best_ask`) — a defensive sentinel for
    /// the engine/risk layer, never expected on a clean feed.
    pub fn is_crossed(&self) -> bool {
        matches!(self.touch(), Some((b, a)) if b.price() >= a.price())
    }

    /// Both touches, present only when neither side is empty.
    fn touch(&self) -> Option<(Level, Level)> {
        self.best_bid().zip(self.best_ask())
    }
}
