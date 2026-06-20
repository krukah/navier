//! A price paired with a size for an execution, fill, or order line — distinct from a
//! resting book rung ([`Level`](crate::level::Level)). Same shape, different meaning: a
//! `Level` is aggregated depth at a price; an `Exec` is a single traded/quoted quantity
//! (CONVENTIONS §10, "Types are all you need").

use crate::price::Price;
use crate::priced::Priced;
use crate::qty::Qty;

/// A `(price, size)` pair for a trade, fill, or order line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Exec {
    price: Price,
    qty: Qty,
}

impl Exec {
    /// An execution/order line at `price` for `qty`.
    pub const fn new(price: Price, qty: Qty) -> Self {
        Self { price, qty }
    }

    /// The price.
    pub const fn price(self) -> Price {
        self.price
    }

    /// The size.
    pub const fn qty(self) -> Qty {
        self.qty
    }
}

impl Priced for Exec {
    fn price(self) -> Price {
        self.price
    }

    fn qty(self) -> Qty {
        self.qty
    }
}
