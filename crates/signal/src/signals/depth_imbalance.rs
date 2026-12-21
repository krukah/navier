//! Multi-level depth-weighted imbalance `I^(L)`.

use base::Level;
use book::Book;

use crate::stats::LevelWeights;

/// The `L`-level depth-weighted imbalance `I^(L) = W_bid / (W_bid + W_ask)`, where
/// `W_side = Σ_{ℓ=1..L} w_ℓ · V_side,ℓ` over the top `L` levels. A distinct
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
    /// Accumulates ascending from the touch (`ℓ = 1..L`), the pinned reduction order.
    pub fn of(&self, book: &Book) -> Option<f64> {
        let bid = self.weigh(book.bids());
        let ask = self.weigh(book.asks());
        (bid + ask > 0.0).then(|| bid / (bid + ask))
    }

    fn weigh(&self, side: &[Level]) -> f64 {
        side.iter()
            .take(self.levels() as usize)
            .enumerate()
            .map(|(rank, level)| self.weights().weight(rank) * level.qty().as_f64())
            .sum()
    }

    const fn levels(&self) -> u8 {
        self.levels
    }

    const fn weights(&self) -> &W {
        &self.weights
    }
}
