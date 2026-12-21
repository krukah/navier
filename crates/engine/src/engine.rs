//! The book-only engine consumer: drains the ingress ring, reseeds a book per `AssetId` from L2
//! snapshots and refreshes its touch from BBO; trades and funding are counted and passed over.

use std::collections::BTreeMap;

use base::AssetId;
use book::Book;
use venue::MarketEvent;

use crate::ring::IngressRx;

/// Drains [`MarketEvent`]s and maintains a reconstructed [`Book`] per instrument, in a
/// `BTreeMap` so any iteration is deterministic.
#[derive(Default)]
pub struct Engine {
    books: BTreeMap<AssetId, Book>,
    applied: u64,
}

impl Engine {
    /// An engine with no instruments seen yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The reconstructed book for `asset`, once a snapshot has arrived for it.
    #[must_use]
    pub fn book(&self, asset: AssetId) -> Option<&Book> {
        self.books().get(&asset)
    }

    /// Total events applied since construction.
    #[must_use]
    pub fn applied(&self) -> u64 {
        self.applied
    }

    fn applied_mut(&mut self) -> &mut u64 {
        &mut self.applied
    }

    /// Apply one event: L2 snapshots reseed a book, BBO refreshes its touch between
    /// snapshots. Trades and funding flow through (counted) and feed later stages.
    pub fn apply(&mut self, event: MarketEvent) {
        match event {
            MarketEvent::L2Snapshot { asset, bids, asks, .. } => {
                self.books_mut().entry(asset).or_default().apply_snapshot(&bids, &asks);
            }
            MarketEvent::Bbo { asset, bid, ask, .. } => self.books_mut().entry(asset).or_default().apply_bbo(bid, ask),
            _ => (),
        }
        *self.applied_mut() += 1;
    }

    /// Drain every event currently queued on the ring, applying each. Returns how many
    /// were processed this pass (the batched drain of one spin iteration).
    pub fn drain(&mut self, rx: &mut IngressRx) -> usize {
        rx.by_ref().fold(0, |count, event| {
            self.apply(event);
            count + 1
        })
    }

    const fn books(&self) -> &BTreeMap<AssetId, Book> {
        &self.books
    }

    fn books_mut(&mut self) -> &mut BTreeMap<AssetId, Book> {
        &mut self.books
    }
}
