//! One instrument's inventory, as strategies see it.

use base::*;

/// One instrument's inventory: the actual signed position and average entry price. Built by
/// the OMS/engine from own-fill loopback (the OMS is the source of truth) and exposed
/// read-only to strategies via [`InventoryView`](crate::InventoryView) — a strategy expresses
/// *desired* exposure through `target_inventory`, never moves actual inventory itself
///. `PnL` and accrued-funding fields extend this as the OMS lands.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Inventory {
    position: SignedQty,
    basis: Option<Pxx>,
}

impl Inventory {
    /// An inventory entry for `position` with optional `basis` (`None` when flat).
    #[must_use]
    pub fn new(position: SignedQty, basis: Option<Pxx>) -> Self {
        Self { position, basis }
    }

    /// A flat entry — zero position, no entry price.
    #[must_use]
    pub fn flat() -> Self {
        Self::default()
    }

    /// The actual signed position (long positive, short negative).
    #[must_use]
    pub fn position(&self) -> SignedQty {
        self.position
    }

    /// The average entry price, or `None` when flat.
    #[must_use]
    pub fn basis(&self) -> Option<Pxx> {
        self.basis
    }
}
