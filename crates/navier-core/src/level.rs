//! A single aggregated price level — shared book vocabulary used by `navier-book`
//! (reconstruction) and `navier-venue` (normalized events).

use crate::money::{Price, Qty};

/// One aggregated `(price, size)` rung of an L2 book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Level {
    price: Price,
    qty: Qty,
}

impl Level {
    /// A level at `price` holding total resting size `qty`.
    pub const fn new(price: Price, qty: Qty) -> Self {
        Self { price, qty }
    }

    /// The level price.
    pub const fn price(self) -> Price {
        self.price
    }

    /// The total resting size at this level.
    pub const fn qty(self) -> Qty {
        self.qty
    }
}
