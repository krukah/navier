//! In-place L2 reconstruction for one instrument.

use navier_core::*;

/// One side of the book: levels kept best-first (bids descending, asks ascending) by
/// price. Updates reuse the backing capacity, so steady-state reconstruction is
/// allocation-free once the ladder has reached its working depth.
struct Ladder {
    side: Side,
    levels: Vec<Level>,
}

impl Ladder {
    fn new(side: Side) -> Self {
        Self {
            side,
            levels: Vec::new(),
        }
    }

    fn levels(&self) -> &[Level] {
        &self.levels
    }

    fn best(&self) -> Option<Level> {
        self.levels.first().copied()
    }

    fn clear(&mut self) {
        self.levels.clear();
    }

    /// Replace the whole ladder from a snapshot, sorting defensively (the venue is
    /// trusted to send best-first, but we do not depend on it).
    fn replace(&mut self, src: &[Level]) {
        self.levels.clear();
        self.levels.extend_from_slice(src);
        self.sort();
    }

    fn sort(&mut self) {
        match self.side {
            Side::Bid => self
                .levels
                .sort_unstable_by_key(|l| std::cmp::Reverse(l.price())),
            Side::Ask => self.levels.sort_unstable_by_key(|l| l.price()),
        }
    }

    /// Apply a single level update: zero size removes the level, otherwise update in
    /// place or insert at the sorted position.
    fn set(&mut self, level: Level) {
        if level.qty().mantissa() == 0 {
            self.remove(level.price());
        } else if let Some(slot) = self.levels.iter_mut().find(|l| l.price() == level.price()) {
            *slot = level;
        } else {
            self.levels
                .insert(self.insertion_index(level.price()), level);
        }
    }

    fn remove(&mut self, price: Price) {
        if let Some(i) = self.levels.iter().position(|l| l.price() == price) {
            self.levels.remove(i);
        }
    }

    /// First index whose price is worse (further from the touch) than `price`.
    fn insertion_index(&self, price: Price) -> usize {
        self.levels
            .iter()
            .position(|l| match self.side {
                Side::Bid => l.price() < price,
                Side::Ask => l.price() > price,
            })
            .unwrap_or(self.levels.len())
    }

    /// Cumulative resting size over the top `depth` levels.
    fn cumulative(&self, depth: usize) -> Qty {
        Qty::from_mantissa(
            self.levels
                .iter()
                .take(depth)
                .map(|l| l.qty().mantissa())
                .sum(),
        )
    }
}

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
    /// estimated microprice lives in `navier-signal`.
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
