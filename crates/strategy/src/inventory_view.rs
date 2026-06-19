//! The shared read-only inventory view (FRAMEWORK §4.3).

use base::*;

use crate::inventory::Inventory;

/// The one inventory view all strategies and the Allocator read each tick, keyed by
/// [`AssetId`] (FRAMEWORK §4.3). It borrows the engine's per-instrument [`Inventory`] buffer —
/// pointer-assembly, no allocation — and is **read-only**: a strategy leans on it to decide
/// reduce-only / target-inventory behavior, but only own fills (via the OMS loopback) move
/// actual inventory. An asset outside the buffer reads as flat.
#[derive(Clone, Copy)]
pub struct InventoryView<'a> {
    inventories: &'a [Inventory],
}

impl<'a> InventoryView<'a> {
    /// Assemble the view over the engine's `inventories` buffer (indexed by `AssetId`).
    pub fn new(inventories: &'a [Inventory]) -> Self {
        Self { inventories }
    }

    fn get(&self, asset: AssetId) -> Option<&Inventory> {
        self.inventories.get(asset.index() as usize)
    }

    /// The actual signed position for `asset` — zero if the asset is outside the buffer.
    pub fn position(&self, asset: AssetId) -> SignedQty {
        self.get(asset)
            .map_or(SignedQty::zero(), Inventory::position)
    }

    /// The average entry price for `asset`, or `None` when flat / out of range.
    pub fn avg_entry(&self, asset: AssetId) -> Option<Price> {
        self.get(asset).and_then(Inventory::avg_entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_inventory_keyed_by_asset_and_flat_out_of_range() {
        let book = [
            Inventory::new(SignedQty::new(Side::Bid, Qty::from_mantissa(300)), None),
            Inventory::flat(),
        ];
        let view = InventoryView::new(&book);
        assert_eq!(view.position(AssetId::new(0)).side(), Some(Side::Bid));
        assert_eq!(view.position(AssetId::new(1)), SignedQty::zero());
        assert_eq!(view.position(AssetId::new(9)), SignedQty::zero()); // out of range → flat
    }
}
