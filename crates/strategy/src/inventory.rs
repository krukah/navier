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
    avg_entry: Option<Price>,
}

impl Inventory {
    /// An inventory entry for `position` with optional `avg_entry` (`None` when flat).
    pub fn new(position: SignedQty, avg_entry: Option<Price>) -> Self {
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
    pub fn avg_entry(&self) -> Option<Price> {
        self.avg_entry
    }
}

impl Default for Inventory {
    fn default() -> Self {
        Self::flat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_is_zero_with_no_entry() {
        let i = Inventory::flat();
        assert_eq!(i.position(), SignedQty::zero());
        assert_eq!(i.avg_entry(), None);
    }

    #[test]
    fn carries_a_signed_position_and_entry() {
        let i = Inventory::new(
            SignedQty::new(Side::Ask, Qty::from_mantissa(500)),
            Some(Price::from_mantissa(100)),
        );
        assert_eq!(i.position().side(), Some(Side::Ask));
        assert_eq!(i.avg_entry(), Some(Price::from_mantissa(100)));
    }
}
