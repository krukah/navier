use base::{AssetId, Exec, Level, MonoInstant, Pxx, Qty, Side, WallMs};
use venue::{MarketEvent, Trade};

use crate::{Engine, ingress};

fn lvl(px: f64, sz: f64) -> Level {
    Level::new(
        Pxx::from_mantissa((px * 1e8) as i64),
        Qty::from_mantissa((sz * 1e8) as i64),
    )
}

fn exc(px: f64, sz: f64) -> Exec {
    Exec::new(
        Pxx::from_mantissa((px * 1e8) as i64),
        Qty::from_mantissa((sz * 1e8) as i64),
    )
}

fn snapshot(asset: u32, bid: f64, ask: f64) -> MarketEvent {
    MarketEvent::L2Snapshot {
        asset: AssetId::new(asset),
        bids: vec![lvl(bid, 1.0)],
        asks: vec![lvl(ask, 1.0)],
        t_mono: MonoInstant::new(0),
        t_wall: WallMs::new(0),
    }
}

#[test]
fn drains_ring_and_reconstructs_book() {
    let (mut tx, mut rx) = ingress(8);
    let mut engine = Engine::new();
    // The control-plane sink shape: a closure that pushes onto the ring producer.
    let mut sink = |event| {
        tx.push(event).ok();
    };
    sink(snapshot(0, 100.0, 101.0));
    sink(MarketEvent::Trade {
        trade: Trade {
            asset: AssetId::new(0),
            aggressor: Side::Bid,
            exec: exc(100.0, 1.0),
        },
        t_mono: MonoInstant::new(1),
    });
    assert_eq!(engine.drain(&mut rx), 2);
    assert_eq!(engine.applied(), 2);
    let book = engine
        .book(AssetId::new(0))
        .expect("book seeded from snapshot");
    assert_eq!(book.mid(), Some(100.5));
}

#[test]
fn later_snapshot_replaces_the_book() {
    let (mut tx, mut rx) = ingress(8);
    let mut engine = Engine::new();
    tx.push(snapshot(2, 100.0, 101.0)).unwrap();
    tx.push(snapshot(2, 200.0, 201.0)).unwrap();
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
    let (mut tx, mut rx) = ingress(8);
    let mut engine = Engine::new();
    tx.push(snapshot(0, 100.0, 101.0)).unwrap();
    tx.push(MarketEvent::Bbo {
        asset: AssetId::new(0),
        bid: Some(lvl(100.5, 2.0)),
        ask: Some(lvl(101.0, 1.0)),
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
