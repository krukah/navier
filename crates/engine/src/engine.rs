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
            } => self
                .books
                .entry(asset)
                .or_default()
                .apply_snapshot(&bids, &asks),
            MarketEvent::Bbo {
                asset, bid, ask, ..
            } => self.books.entry(asset).or_default().apply_bbo(bid, ask),
            _ => (),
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
