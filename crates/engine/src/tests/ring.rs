use base::{AssetId, MonoInstant, WallMs};
use venue::MarketEvent;

use crate::ingress;

fn snapshot(asset: u32) -> MarketEvent {
    MarketEvent::L2Snapshot {
        asset: AssetId::new(asset),
        bids: Vec::new(),
        asks: Vec::new(),
        t_mono: MonoInstant::new(0),
        t_wall: WallMs::new(0),
    }
}

#[test]
fn events_round_trip_in_order() {
    let (mut tx, mut rx) = ingress(4);
    tx.push(snapshot(0)).unwrap();
    tx.push(snapshot(1)).unwrap();
    assert!(
        matches!(rx.pop(), Some(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(0))
    );
    assert!(
        matches!(rx.pop(), Some(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(1))
    );
    assert!(rx.pop().is_none());
}

#[test]
fn full_ring_hands_the_event_back() {
    let (mut tx, _rx) = ingress(1);
    tx.push(snapshot(0)).unwrap();
    assert!(tx.is_full());
    assert!(
        matches!(tx.push(snapshot(9)), Err(MarketEvent::L2Snapshot { asset, .. }) if asset == AssetId::new(9))
    );
}
