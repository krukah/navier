//! The engine consumer: drains the ingress ring and drives per-instrument book
//! reconstruction.
//!
//! Phase-1 scope. The full spin loop is `book → signal → strategy → allocator → risk →
//! oms → plan` (RUNTIME §1); only the `book` stage exists, so the engine reseeds a book
//! per `AssetId` from L2 snapshots and refreshes its touch from BBO. Trades and funding
//! flow through (counted) until the signal stage consumes them in Phase 2. The pinned
//! busy-spin thread, the downstream stages, and the egress ring land later; this is the
//! consumer those stages will hang off.

use std::collections::BTreeMap;

use base::AssetId;
use book::Book;
use venue::MarketEvent;

use crate::ingress_rx::IngressRx;

/// Drains [`MarketEvent`]s and maintains a reconstructed [`Book`] per instrument.
/// `BTreeMap` (not `HashMap`) so any iteration is deterministic (CONVENTIONS §4).
#[derive(Default)]
pub struct Engine {
    books: BTreeMap<AssetId, Book>,
    applied: u64,
}

impl Engine {
    /// An engine with no instruments seen yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The reconstructed book for `asset`, once a snapshot has arrived for it.
    pub fn book(&self, asset: AssetId) -> Option<&Book> {
        self.books.get(&asset)
    }

    /// Total events applied since construction.
    pub fn applied(&self) -> u64 {
        self.applied
    }

    /// Apply one event: L2 snapshots reseed a book, BBO refreshes its touch between
    /// snapshots. Trades and funding flow through (counted) and feed later stages.
    pub fn apply(&mut self, event: MarketEvent) {
        match event {
            MarketEvent::L2Snapshot {
                asset, bids, asks, ..
            } => {
                self.books
                    .entry(asset)
                    .or_default()
                    .apply_snapshot(&bids, &asks);
            }
            MarketEvent::Bbo {
                asset, bid, ask, ..
            } => {
                self.books.entry(asset).or_default().apply_bbo(bid, ask);
            }
            _ => {}
        }
        self.applied += 1;
    }

    /// Drain every event currently queued on the ring, applying each. Returns how many
    /// were processed this pass (the batched drain of one spin iteration).
    pub fn drain(&mut self, rx: &mut IngressRx) -> usize {
        let mut count = 0;
        while let Some(event) = rx.pop() {
            self.apply(event);
            count += 1;
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ring::ingress;
    use base::{Exec, Level, MonoInstant, Price, Qty, Side, WallMs};
    use venue::Trade;

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    fn exc(px: f64, sz: f64) -> Exec {
        Exec::new(
            Price::from_mantissa((px * 1e8) as i64),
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
}
