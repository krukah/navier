//! One maker level of a composed target book.

use crate::exec::Exec;
use crate::notional::Notional;
use crate::price::Price;
use crate::priced::Priced;
use crate::qty::Qty;

/// One resting maker (`Alo`) level of a [`TargetBook`](crate::TargetBook): an order line
/// ([`Exec`]) plus whether it may only reduce the position. Shared `base` vocabulary because it is
/// the contract that crosses `strategy` (Allocator output) → `risk` (gate) → `oms` (diff) — the one
/// type all three speak (ARCHITECTURE: those crates share only `base`). Wraps the same [`Exec`]
/// line that the OMS `RestingOrder` holds, so the diff matches target against belief over one inner
/// type. All target-book levels are maker-only by construction (taker intents take a separate
/// path), so maker-ness is not a per-level flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetLevel {
    exec: Exec,
    reduce_only: bool,
}

impl TargetLevel {
    /// A level at `price` for `qty`, reduce-only iff `reduce_only`.
    pub fn new(price: Price, qty: Qty, reduce_only: bool) -> Self {
        Self {
            exec: Exec::new(price, qty),
            reduce_only,
        }
    }

    /// The level price.
    pub fn price(self) -> Price {
        self.exec().price()
    }

    /// The level size.
    pub fn qty(self) -> Qty {
        self.exec().qty()
    }

    /// The level's price and size as an [`Exec`].
    pub fn exec(self) -> Exec {
        self.exec
    }

    /// Whether the level may only reduce the position.
    pub fn is_reduce_only(self) -> bool {
        self.reduce_only
    }

    /// The level's quote-currency notional `price · qty`.
    pub fn notional(self) -> Notional {
        self.exec().notional()
    }
}
