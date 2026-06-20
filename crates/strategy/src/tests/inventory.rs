use base::*;

use crate::Inventory;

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
        Some(Pxx::from_mantissa(100)),
    );
    assert_eq!(i.position().side(), Some(Side::Ask));
    assert_eq!(i.avg_entry(), Some(Pxx::from_mantissa(100)));
}
