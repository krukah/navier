//! A single aggregated price level — shared book vocabulary used by `book`
//! (reconstruction) and `venue` (normalized events).

use crate::price::Pxx;
use crate::priced::Priced;
use crate::qty::Qty;

/// One aggregated `(price, size)` rung of an L2 book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Level {
    price: Pxx,
    qty: Qty,
}

impl Level {
    /// A level at `price` holding total resting size `qty`.
    pub const fn new(price: Pxx, qty: Qty) -> Self {
        Self { price, qty }
    }

    /// The level price.
    pub const fn price(self) -> Pxx {
        self.price
    }

    /// The total resting size at this level.
    pub const fn qty(self) -> Qty {
        self.qty
    }
}

impl Priced for Level {
    fn price(self) -> Pxx {
        self.price
    }

    fn qty(self) -> Qty {
        self.qty
    }
}
