//! One instrument's inventory, as strategies see it (FRAMEWORK §4.3).

use base::*;

/// One instrument's inventory: the actual signed position and average entry price. Built by
/// the OMS/engine from own-fill loopback (the OMS is the source of truth) and exposed
/// read-only to strategies via [`InventoryView`](crate::InventoryView) — a strategy expresses
/// *desired* exposure through `target_inventory`, never moves actual inventory itself
/// (FRAMEWORK §4.3). PnL and accrued-funding fields extend this as the OMS lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inventory {
    position: SignedQty,
    avg_entry: Option<Pxx>,
}

impl Inventory {
    /// An inventory entry for `position` with optional `avg_entry` (`None` when flat).
    pub fn new(position: SignedQty, avg_entry: Option<Pxx>) -> Self {
        Self {
            position,
            avg_entry,
        }
    }

    /// A flat entry — zero position, no entry price.
    pub fn flat() -> Self {
        Self {
            position: SignedQty::zero(),
            avg_entry: None,
        }
    }

    /// The actual signed position (long positive, short negative).
    pub fn position(&self) -> SignedQty {
        self.position
    }

    /// The average entry price, or `None` when flat.
    pub fn avg_entry(&self) -> Option<Pxx> {
        self.avg_entry
    }
}

impl Default for Inventory {
    fn default() -> Self {
        Self::flat()
    }
}
