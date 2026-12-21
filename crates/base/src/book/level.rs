//! A single aggregated price level — shared book vocabulary used by `book`
//! (reconstruction) and `venue` (normalized events).

use crate::book::Priced;
use crate::pxx::Pxx;
use crate::qty::Qty;

/// One aggregated `(price, size)` rung of an L2 book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Level {
    pxx: Pxx,
    qty: Qty,
}

impl Level {
    /// A level at `price` holding total resting size `qty`.
    #[must_use]
    pub const fn new(pxx: Pxx, qty: Qty) -> Self {
        Self { pxx, qty }
    }

    /// The level price.
    #[must_use]
    pub const fn price(self) -> Pxx {
        self.pxx
    }

    /// The total resting size at this level.
    #[must_use]
    pub const fn qty(self) -> Qty {
        self.qty
    }
}

impl Priced for Level {
    fn pxx(self) -> Pxx {
        self.price()
    }

    fn qty(self) -> Qty {
        self.qty()
    }
}
