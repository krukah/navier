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

#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn lvl(price: f64, qty: f64) -> Level {
        Level::new(px(price), Qty::from_mantissa((qty * 1e8) as i64))
    }

    fn seeded() -> Book {
        let mut book = Book::new();
        book.apply_snapshot(
            &[lvl(99.0, 3.0), lvl(98.0, 5.0), lvl(100.0, 1.0)],
            &[lvl(102.0, 4.0), lvl(101.0, 2.0)],
        );
        book
    }

    #[test]
    fn empty_book_has_no_fair_value() {
        let book = Book::new();
        assert_eq!(book.best_bid(), None);
        assert_eq!(book.mid(), None);
        assert_eq!(book.spread(), None);
        assert_eq!(book.imbalance(), None);
        assert_eq!(book.weighted_mid(), None);
        assert!(!book.is_crossed());
    }

    #[test]
    fn snapshot_sorts_both_sides_best_first() {
        let book = seeded();
        assert_eq!(book.best_bid(), Some(lvl(100.0, 1.0)));
        assert_eq!(book.best_ask(), Some(lvl(101.0, 2.0)));
        assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
        assert!(book.asks().windows(2).all(|w| w[0].price() < w[1].price()));
        assert!(!book.is_crossed());
    }

    #[test]
    fn mid_and_spread_use_the_touch() {
        let book = seeded();
        assert_eq!(book.mid(), Some(100.5));
        assert_eq!(book.spread(), Some(1.0));
    }

    #[test]
    fn bbo_tightens_the_touch_and_keeps_depth() {
        let mut book = seeded();
        // A new best bid inside the spread, new best ask one level in.
        book.apply_bbo(Some(lvl(100.5, 2.0)), Some(lvl(101.0, 9.0)));
        assert_eq!(book.best_bid(), Some(lvl(100.5, 2.0)));
        assert_eq!(book.best_ask().unwrap().qty().as_f64(), 9.0); // 101 qty refreshed
        // Depth behind the touch survives.
        assert!(book.bids().iter().any(|l| l.price() == px(99.0)));
    }

    #[test]
    fn bbo_drops_levels_consumed_above_the_new_best() {
        let mut book = seeded();
        // Best bid fell to 99: the 100 level was consumed.
        book.apply_bbo(Some(lvl(99.0, 3.0)), None);
        assert_eq!(book.best_bid(), Some(lvl(99.0, 3.0)));
        assert!(book.bids().iter().all(|l| l.price() != px(100.0)));
        assert!(book.asks().is_empty()); // None empties the side
    }

    #[test]
    fn weighted_mid_matches_the_best_level_identity() {
        let book = seeded();
        let (mid, spread, i) = (
            book.mid().unwrap(),
            book.spread().unwrap(),
            book.imbalance().unwrap(),
        );
        // P_wmid == M + (I − ½)·S, to float tolerance.
        assert!((book.weighted_mid().unwrap() - (mid + (i - 0.5) * spread)).abs() < 1e-9);
    }

    #[test]
    fn balanced_touch_gives_half_imbalance_and_wmid_equals_mid() {
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 2.0)], &[lvl(101.0, 2.0)]);
        assert_eq!(book.imbalance(), Some(0.5));
        assert!((book.weighted_mid().unwrap() - book.mid().unwrap()).abs() < 1e-9);
    }

    #[test]
    fn set_inserts_updates_and_removes_in_order() {
        let mut book = seeded();
        // Insert a new best bid.
        book.set(Side::Bid, lvl(100.5, 2.0));
        assert_eq!(book.best_bid(), Some(lvl(100.5, 2.0)));
        // Update existing level size.
        book.set(Side::Bid, lvl(100.0, 9.0));
        assert_eq!(
            book.bids()
                .iter()
                .find(|l| l.price() == px(100.0))
                .unwrap()
                .qty()
                .as_f64(),
            9.0
        );
        // Zero size removes the level.
        book.set(Side::Bid, lvl(100.5, 0.0));
        assert!(book.bids().iter().all(|l| l.price() != px(100.5)));
        assert!(book.bids().windows(2).all(|w| w[0].price() > w[1].price()));
    }

    #[test]
    fn depth_sums_cumulative_size() {
        let book = seeded();
        // Top two bids: 1.0 + 3.0.
        assert_eq!(book.depth(Side::Bid, 2).as_f64(), 4.0);
        // More than available clamps to the whole side: 1.0 + 3.0 + 5.0.
        assert_eq!(book.depth(Side::Bid, 9).as_f64(), 9.0);
    }

    #[test]
    fn crossed_book_is_detected() {
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(101.0, 1.0)], &[lvl(100.0, 1.0)]);
        assert!(book.is_crossed());
    }
}
