//! One side of the book: a price-sorted, in-place-updated level ladder.

use base::*;

/// One side of the book: levels kept best-first (bids descending, asks ascending) by
/// price. Updates reuse the backing capacity, so steady-state reconstruction is
/// allocation-free once the ladder has reached its working depth.
pub(crate) struct Ladder {
    side: Side,
    levels: Vec<Level>,
}

impl Ladder {
    pub(crate) fn new(side: Side) -> Self {
        Self {
            side,
            levels: Vec::new(),
        }
    }

    pub(crate) fn levels(&self) -> &[Level] {
        &self.levels
    }

    fn levels_mut(&mut self) -> &mut Vec<Level> {
        &mut self.levels
    }

    pub(crate) fn best(&self) -> Option<Level> {
        self.levels().first().copied()
    }

    pub(crate) fn clear(&mut self) {
        self.levels_mut().clear();
    }

    /// Replace the whole ladder from a snapshot, sorting defensively (the venue is
    /// trusted to send best-first, but we do not depend on it).
    pub(crate) fn replace(&mut self, src: &[Level]) {
        self.levels_mut().clear();
        self.levels_mut().extend_from_slice(src);
        self.sort();
    }

    fn sort(&mut self) {
        match self.side() {
            Side::Bid => self.levels_mut().sort_unstable_by_key(|l| std::cmp::Reverse(l.price())),
            Side::Ask => self.levels_mut().sort_unstable_by_key(|&l| l.price()),
        }
    }

    /// Apply a single level update: zero size removes the level, otherwise update in
    /// place or insert at the sorted position.
    pub(crate) fn set(&mut self, level: Level) {
        if level.qty().mantissa() == 0 {
            self.remove(level.price());
        } else if let Some(slot) = self.levels_mut().iter_mut().find(|l| l.price() == level.price()) {
            *slot = level;
        } else {
            let at = self.insertion_index(level.price());
            self.levels_mut().insert(at, level);
        }
    }

    /// Refresh the touch from a BBO update: drop levels more aggressive than `touch` (they
    /// were consumed), then set it. `None` empties the side.
    pub(crate) fn refresh_touch(&mut self, touch: Option<Level>) {
        match touch {
            None => self.levels_mut().clear(),
            Some(level) => {
                let side = self.side();
                self.levels_mut().retain(|l| match side {
                    Side::Bid => l.price() <= level.price(),
                    Side::Ask => l.price() >= level.price(),
                });
                self.set(level);
            }
        }
    }

    fn remove(&mut self, price: Pxx) {
        if let Some(i) = self.levels().iter().position(|l| l.price() == price) {
            self.levels_mut().remove(i);
        }
    }

    /// First index whose price is worse (further from the touch) than `price`.
    fn insertion_index(&self, price: Pxx) -> usize {
        self.levels()
            .iter()
            .position(|l| match self.side() {
                Side::Bid => l.price() < price,
                Side::Ask => l.price() > price,
            })
            .unwrap_or(self.levels().len())
    }

    /// Cumulative resting size over the top `depth` levels.
    pub(crate) fn cumulative(&self, depth: usize) -> Qty {
        Qty::from_mantissa(self.levels().iter().take(depth).map(|l| l.qty().mantissa()).sum())
    }

    const fn side(&self) -> Side {
        self.side
    }
}
