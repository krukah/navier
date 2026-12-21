use base::{Pxx, Side};

/// The level a resting order sits at: its side and limit price.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RestingLevel {
    side: Side,
    price: Pxx,
}

impl RestingLevel {
    pub(crate) fn new(side: Side, price: Pxx) -> Self {
        Self { side, price }
    }

    /// Whether a trade removes liquidity at or through this level: a sell-aggressor at/below a
    /// resting bid, or a buy-aggressor at/above a resting ask. A print *through* the level counts.
    pub(crate) fn reaches(self, aggressor: Side, traded: Pxx) -> bool {
        match self.side() {
            Side::Bid => aggressor == Side::Ask && traded <= self.price(),
            Side::Ask => aggressor == Side::Bid && traded >= self.price(),
        }
    }

    const fn price(&self) -> Pxx {
        self.price
    }

    const fn side(self) -> Side {
        self.side
    }
}
