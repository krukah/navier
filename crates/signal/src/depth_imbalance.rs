//! Multi-level depth-weighted imbalance `I^(L)` (SIGNALS §3).

use base::Level;
use book::Book;

use crate::level_weights::LevelWeights;

/// The `L`-level depth-weighted imbalance `I^(L) = W_bid / (W_bid + W_ask)`, where
/// `W_side = Σ_{ℓ=1..L} w_ℓ · V_side,ℓ` over the top `L` levels (SIGNALS §3). A distinct
/// feature from best-level `I` — a book-pressure signal, **not** an alternate microprice (the
/// `P_wmid` identity is best-level only). `None` on an empty book. Parameterized by an
/// injected [`LevelWeights`] policy (the seam) and depth `L`.
pub struct DepthImbalance<W> {
    levels: u8,
    weights: W,
}

impl<W> DepthImbalance<W>
where
    W: LevelWeights,
{
    /// A depth imbalance over the top `levels` rungs, weighted by `weights`.
    pub fn new(levels: u8, weights: W) -> Self {
        Self { levels, weights }
    }

    /// `I^(L)` for the current book, or `None` when both sides weigh to zero (empty book).
    /// Accumulates ascending from the touch (`ℓ = 1..L`), the pinned reduction order (§9.1).
    pub fn of(&self, book: &Book) -> Option<f64> {
        let bid = self.weigh(book.bids());
        let ask = self.weigh(book.asks());
        (bid + ask > 0.0).then(|| bid / (bid + ask))
    }

    fn weigh(&self, side: &[Level]) -> f64 {
        side.iter()
            .take(self.levels as usize)
            .enumerate()
            .map(|(rank, level)| self.weights.weight(rank) * level.qty().as_f64())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exp_decay::ExpDecay;
    use base::{Price, Qty};

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    fn reference() -> Book {
        // The committed fixture's snapshot: 3 levels per side.
        let mut book = Book::new();
        book.apply_snapshot(
            &[lvl(100.0, 3.0), lvl(99.5, 5.0), lvl(99.0, 8.0)],
            &[lvl(100.5, 2.0), lvl(101.0, 4.0), lvl(101.5, 6.0)],
        );
        book
    }

    #[test]
    fn golden_vector_matches_the_hand_checked_value() {
        // ρ=0.5, L=5: W_bid = 3 + 0.5·5 + 0.25·8 = 7.5; W_ask = 2 + 0.5·4 + 0.25·6 = 5.5.
        let i = DepthImbalance::new(5, ExpDecay::new(0.5))
            .of(&reference())
            .unwrap();
        assert!((i - 7.5 / 13.0).abs() <= 1e-12);
    }

    #[test]
    fn reduces_to_best_level_imbalance_at_l_one() {
        // L=1 ignores depth: 3 / (3 + 2) = 0.6, the best-level I.
        let i = DepthImbalance::new(1, ExpDecay::new(0.5))
            .of(&reference())
            .unwrap();
        assert!((i - 0.6).abs() <= 1e-12);
    }

    #[test]
    fn empty_book_has_no_imbalance() {
        assert_eq!(
            DepthImbalance::new(5, ExpDecay::new(0.5)).of(&Book::new()),
            None
        );
    }
}
