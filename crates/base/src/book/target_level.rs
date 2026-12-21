//! One maker level of a composed target book.

use crate::book::{Exec, Priced};
use crate::notional::Notional;
use crate::pxx::Pxx;
use crate::qty::Qty;

/// One resting maker (`Alo`) level of a [`TargetBook`](crate::TargetBook): an [`Exec`] plus whether
/// it may only reduce the position. The OMS `RestingOrder` wraps the same [`Exec`], so the diff
/// matches target against belief over one inner type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetLevel {
    exec: Exec,
    reduce_only: bool,
}

impl TargetLevel {
    /// A level at `price` for `qty`.
    pub fn new(price: Pxx, qty: Qty, reduce_only: bool) -> Self {
        Self {
            exec: Exec::new(price, qty),
            reduce_only,
        }
    }

    /// The level price.
    pub fn price(self) -> Pxx {
        self.exec().price()
    }

    /// The level size.
    pub fn qty(self) -> Qty {
        self.exec().qty()
    }

    /// The level as an [`Exec`].
    pub fn exec(self) -> Exec {
        self.exec
    }

    /// Whether the level may only reduce the position.
    pub fn is_reduce_only(self) -> bool {
        self.reduce_only
    }

    /// The level's notional.
    pub fn notional(self) -> Notional {
        self.exec().notional()
    }
}
