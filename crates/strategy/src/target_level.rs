//! One maker level of a composed target book (ALLOCATOR §3.4).

use base::*;

/// One resting maker (`Alo`) level of a [`TargetBook`](crate::TargetBook): a tick-valid price,
/// a lot-valid size, and whether it may only reduce the position. All target-book levels are
/// maker-only by construction (taker intents take a separate, budgeted path — ALLOCATOR §6),
/// so maker-ness is not a per-level flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetLevel {
    price: Price,
    qty: Qty,
    reduce_only: bool,
}

impl TargetLevel {
    /// A level at `price` for `qty`, reduce-only iff `reduce_only`.
    pub fn new(price: Price, qty: Qty, reduce_only: bool) -> Self {
        Self {
            price,
            qty,
            reduce_only,
        }
    }

    /// The level price.
    pub fn price(&self) -> Price {
        self.price
    }

    /// The level size.
    pub fn qty(&self) -> Qty {
        self.qty
    }

    /// Whether the level may only reduce the position.
    pub fn is_reduce_only(&self) -> bool {
        self.reduce_only
    }

    /// The level's quote-currency notional `price · qty`.
    pub fn notional(&self) -> Notional {
        Notional::of(self.price, self.qty)
    }
}
