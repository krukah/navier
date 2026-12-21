//! A price paired with a size for an execution, fill, or order line — distinct from a
//! resting book rung ([`Level`](crate::book::Level)). Same shape, different meaning: a
//! `Level` is aggregated depth at a price; an `Exec` is a single traded/quoted quantity.

use crate::book::Priced;
use crate::pxx::Pxx;
use crate::qty::Qty;

/// A `(price, size)` pair for a trade, fill, or order line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Exec {
    price: Pxx,
    qty: Qty,
}

impl Exec {
    /// An execution/order line at `price` for `qty`.
    #[must_use]
    pub const fn new(price: Pxx, qty: Qty) -> Self {
        Self { price, qty }
    }

    /// The price.
    #[must_use]
    pub const fn price(self) -> Pxx {
        self.price
    }

    /// The size.
    #[must_use]
    pub const fn qty(self) -> Qty {
        self.qty
    }
}

impl Priced for Exec {
    fn pxx(self) -> Pxx {
        self.price()
    }

    fn qty(self) -> Qty {
        self.qty()
    }
}
