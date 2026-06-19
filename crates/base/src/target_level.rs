//! One maker level of a composed target book.

use crate::exec::Exec;
use crate::notional::Notional;
use crate::price::Price;
use crate::qty::Qty;

/// One resting maker (`Alo`) level of a [`TargetBook`](crate::TargetBook): a tick-valid price,
/// a lot-valid size, and whether it may only reduce the position. Shared `base` vocabulary
/// because it is the contract that crosses `strategy` (Allocator output) → `risk` (gate) →
/// `oms` (diff) — the one type all three speak (ARCHITECTURE: those crates share only `base`).
/// All target-book levels are maker-only by construction (taker intents take a separate path),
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
    pub fn price(self) -> Price {
        self.price
    }

    /// The level size.
    pub fn qty(self) -> Qty {
        self.qty
    }

    /// The level's price and size as an [`Exec`].
    pub fn exec(self) -> Exec {
        Exec::new(self.price, self.qty)
    }

    /// Whether the level may only reduce the position.
    pub fn is_reduce_only(self) -> bool {
        self.reduce_only
    }

    /// The level's quote-currency notional `price · qty`.
    pub fn notional(self) -> Notional {
        Notional::of(self.price, self.qty)
    }
}
