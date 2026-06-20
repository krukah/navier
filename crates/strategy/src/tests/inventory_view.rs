use base::*;

use crate::{Inventory, InventoryView};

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
