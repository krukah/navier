use base::AssetId;
use venue::{MarketEvent, OrderAction, OrderPlan};

use super::fixture::Fixture;
use crate::{EgressTx, IngressTx};

#[test]
fn events_round_trip_in_order() {
    let (mut tx, mut rx) = IngressTx::ring(4);
    tx.push(Fixture::blank(0)).unwrap();
    tx.push(Fixture::blank(1)).unwrap();
    assert!(matches!(rx.next(), Some(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(0)));
    assert!(matches!(rx.next(), Some(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(1)));
    assert!(rx.next().is_none());
}

#[test]
fn full_ring_hands_the_event_back() {
    let (mut tx, _rx) = IngressTx::ring(1);
    tx.push(Fixture::blank(0)).unwrap();
    assert!(tx.is_full());
    assert!(
        matches!(tx.push(Fixture::blank(9)), Err(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(9))
    );
}

#[test]
fn egress_plans_round_trip_and_hand_back_when_full() {
    let (mut tx, mut rx) = EgressTx::ring(1);
    let plan = OrderPlan {
        actions: vec![OrderAction::Cancel(Vec::new())],
    };
    tx.push(plan.clone()).unwrap();
    assert!(tx.is_full());
    // A full ring hands the plan back.
    assert!(matches!(tx.push(plan), Err(p) if p.actions.len() == 1));
    assert_eq!(rx.next().map(|p| p.actions.len()), Some(1));
    assert!(rx.next().is_none());
}
