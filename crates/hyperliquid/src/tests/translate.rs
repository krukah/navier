use base::{AssetId, Cloid, Exec, Oid, Pxx, Qty, Side};
use venue::{OrderAction as VenueAction, OrderPlan, PlaceOrder};

use crate::{
    BatchModifyAction, CancelAction, CancelByCloidAction, L1Action, ModifyTarget, OrderAction, OrderWire, Tif,
};

const BTC: AssetId = AssetId::new(0);

/// A BTC quote: side, decimal price, decimal size, cloid.
struct Quote(Side, &'static str, &'static str, u128);

impl Quote {
    fn place(self) -> PlaceOrder {
        let Self(side, price, size, cloid) = self;
        PlaceOrder {
            asset: BTC,
            side,
            exec: Exec::new(Pxx::from_decimal_str(price).unwrap(), Qty::from_decimal_str(size).unwrap()),
            cloid: Cloid::new(cloid),
            reduce_only: false,
        }
    }
}

#[test]
fn place_maps_to_an_alo_order_with_wire_px_sz_and_cloid() {
    let plan = OrderPlan {
        actions: vec![VenueAction::Place(vec![Quote(Side::Bid, "50000", "0.001", 1).place()])],
    };
    let expect = vec![L1Action::Order(OrderAction::new(vec![OrderWire::new(
        0,
        true,
        "50000".to_string(),
        "0.001".to_string(),
        false,
        Tif::Alo,
        Some("0x00000000000000000000000000000001".to_string()),
    )]))];
    assert_eq!(L1Action::translate(BTC, &plan), expect);
}

#[test]
fn cancel_by_cloid_carries_asset_and_padded_hex() {
    let plan = OrderPlan {
        actions: vec![VenueAction::CancelByCloid(vec![Cloid::new(1), Cloid::new(255)])],
    };
    let expect = vec![L1Action::CancelByCloid(CancelByCloidAction::new([
        (0u32, "0x00000000000000000000000000000001".to_string()),
        (0u32, "0x000000000000000000000000000000ff".to_string()),
    ]))];
    assert_eq!(L1Action::translate(BTC, &plan), expect);
}

#[test]
fn cancel_by_oid_carries_asset_and_oid() {
    let plan = OrderPlan {
        actions: vec![VenueAction::Cancel(vec![Oid::new(77)])],
    };
    let expect = vec![L1Action::Cancel(CancelAction::new([(0u32, 77u64)]))];
    assert_eq!(L1Action::translate(BTC, &plan), expect);
}

#[test]
fn batch_modify_targets_the_resting_order_by_cloid() {
    let plan = OrderPlan {
        actions: vec![VenueAction::BatchModify(vec![
            Quote(Side::Ask, "50001", "0.002", 1).place(),
        ])],
    };
    let expect = vec![L1Action::BatchModify(BatchModifyAction::new([(
        ModifyTarget::Cloid("0x00000000000000000000000000000001".to_string()),
        OrderWire::new(
            0,
            false,
            "50001".to_string(),
            "0.002".to_string(),
            false,
            Tif::Alo,
            Some("0x00000000000000000000000000000001".to_string()),
        ),
    )]))];
    assert_eq!(L1Action::translate(BTC, &plan), expect);
}

#[test]
fn a_grouped_plan_yields_one_l1_action_per_venue_action() {
    let plan = OrderPlan {
        actions: vec![
            VenueAction::CancelByCloid(vec![Cloid::new(9)]),
            VenueAction::Place(vec![Quote(Side::Bid, "50000", "0.001", 10).place()]),
        ],
    };
    let out = L1Action::translate(BTC, &plan);
    assert_eq!(out.len(), 2);
    assert!(matches!(out[0], L1Action::CancelByCloid(_)));
    assert!(matches!(out[1], L1Action::Order(_)));
}
