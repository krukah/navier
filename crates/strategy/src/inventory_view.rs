//! The shared read-only inventory view.

use base::*;

use crate::inventory::Inventory;

/// The one inventory view all strategies and the Allocator read each tick, keyed by
/// [`AssetId`]. It borrows the engine's per-instrument [`Inventory`] buffer —
/// pointer-assembly, no allocation — and is **read-only**: a strategy leans on it to decide
/// reduce-only / target-inventory behavior, but only own fills (via the OMS loopback) move
/// actual inventory. An asset outside the buffer reads as flat.
#[derive(Clone, Copy)]
pub struct InventoryView<'held> {
    inventories: &'held [Inventory],
}

impl<'held> InventoryView<'held> {
    /// Assemble the view over the engine's `inventories` buffer (indexed by `AssetId`).
    pub fn new(inventories: &'held [Inventory]) -> Self {
        Self { inventories }
    }

    fn get(&self, asset: AssetId) -> Option<&Inventory> {
        self.inventories().get(asset.index() as usize)
    }

    /// The actual signed position for `asset` — zero if the asset is outside the buffer.
    pub fn position(&self, asset: AssetId) -> SignedQty {
        self.get(asset).map_or(SignedQty::zero(), Inventory::position)
    }

    /// The average entry price for `asset`, or `None` when flat / out of range.
    pub fn basis(&self, asset: AssetId) -> Option<Pxx> {
        self.get(asset).and_then(Inventory::basis)
    }

    const fn inventories(&self) -> &'held [Inventory] {
        self.inventories
    }
}
