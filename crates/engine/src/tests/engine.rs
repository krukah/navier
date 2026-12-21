use base::{AssetId, MonoInstant, Side};
use venue::{MarketEvent, Trade};

use super::fixture::Fixture;
use crate::{Engine, IngressTx};

#[test]
fn drains_ring_and_reconstructs_book() {
    let (mut tx, mut rx) = IngressTx::ring(8);
    let mut engine = Engine::new();
    // The control-plane sink shape: a closure that pushes onto the ring producer.
    let mut sink = |event| {
        tx.push(event).ok();
    };
    sink(Fixture::snapshot(0, 100.0, 101.0));
    sink(MarketEvent::Trade {
        trade: Trade {
            asset: AssetId::new(0),
            aggressor: Side::Bid,
            exec: Fixture::exec(100.0, 1.0),
        },
        t_mono: MonoInstant::new(1),
    });
    assert_eq!(engine.drain(&mut rx), 2);
    assert_eq!(engine.applied(), 2);
    let book = engine.book(AssetId::new(0)).expect("book seeded from snapshot");
    assert_eq!(book.mid(), Some(100.5));
}

#[test]
fn later_snapshot_replaces_the_book() {
    let (mut tx, mut rx) = IngressTx::ring(8);
    let mut engine = Engine::new();
    tx.push(Fixture::snapshot(2, 100.0, 101.0)).unwrap();
    tx.push(Fixture::snapshot(2, 200.0, 201.0)).unwrap();
    engine.drain(&mut rx);
    assert_eq!(
        engine
            .book(AssetId::new(2))
            .unwrap()
            .best_bid()
            .unwrap()
            .price()
            .as_f64(),
        200.0
    );
}

#[test]
fn bbo_refreshes_the_touch_between_snapshots() {
    let (mut tx, mut rx) = IngressTx::ring(8);
    let mut engine = Engine::new();
    tx.push(Fixture::snapshot(0, 100.0, 101.0)).unwrap();
    tx.push(MarketEvent::Bbo {
        asset: AssetId::new(0),
        bid: Some(Fixture::lvl(100.5, 2.0)),
        ask: Some(Fixture::lvl(101.0, 1.0)),
        t_mono: MonoInstant::new(1),
    })
    .unwrap();
    engine.drain(&mut rx);
    assert_eq!(
        engine
            .book(AssetId::new(0))
            .unwrap()
            .best_bid()
            .unwrap()
            .price()
            .as_f64(),
        100.5
    );
}

#[test]
fn unknown_book_is_none() {
    let engine = Engine::new();
    assert!(engine.book(AssetId::new(7)).is_none());
}
