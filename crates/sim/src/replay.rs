//! The replay-parity harness: a recorded session → the signal substrate → a feature
//! trajectory (RESEARCH §4, CONVENTIONS §6).

use std::collections::BTreeMap;

use base::{AssetId, MonoInstant};
use book::Book;
use signal::{Cvd, Fair, FundingCtx, Ofi};
use venue::{MarketDataSource, MarketEvent};

use crate::feature_row::FeatureRow;

/// Per-instrument substrate state — the same `book` + `signal` accumulators the live engine
/// folds events into, so replaying a recorded stream exercises the **same** signal paths
/// (ADR-0003). Reseeds the OFI accumulator on each snapshot, matching the resync rule.
#[derive(Default)]
struct AssetState {
    book: Book,
    cvd: Cvd,
    ofi: Ofi,
    funding: Option<FundingCtx>,
}

impl AssetState {
    fn row(&mut self, asset: AssetId, t: MonoInstant, window: u64) -> FeatureRow {
        let fair = Fair::from_book(&self.book);
        FeatureRow {
            t_mono: t,
            asset,
            best_bid: self.book.best_bid().map(|l| l.price()),
            best_ask: self.book.best_ask().map(|l| l.price()),
            mid: fair.mid(),
            spread: fair.spread(),
            imbalance: fair.imbalance(),
            microprice: fair.microprice(),
            cvd: self.cvd.cvd(),
            ofi: self.ofi.ofi(t, window),
            oracle: self.funding.map(|f| f.oracle()),
            mark: self.funding.map(|f| f.mark()),
        }
    }
}

/// Drives a recorded `MarketEvent` stream through the signal substrate, emitting one
/// [`FeatureRow`] per event. The trajectory is the parity artifact: two replays of one
/// session (or a live vs sim run) must produce row sequences that agree under
/// [`FeatureRow::parity_eq`] — exact for fixed-point, within `ε_sig` for floats (RESEARCH §4.2).
///
/// `ofi_window` is the injected OFI/flow window (nanoseconds); the harness reproduces it
/// identically across replays so the windowed features are themselves a parity surface.
#[derive(Default)]
pub struct Replay {
    ofi_window: u64,
    assets: BTreeMap<AssetId, AssetState>,
}

/// The event's instrument and monotonic ordering key.
fn key(event: &MarketEvent) -> (AssetId, MonoInstant) {
    match event {
        MarketEvent::L2Snapshot { asset, t_mono, .. }
        | MarketEvent::Bbo { asset, t_mono, .. }
        | MarketEvent::FundingCtx { asset, t_mono, .. }
        | MarketEvent::OwnOrderUpdate { asset, t_mono, .. }
        | MarketEvent::OwnFill { asset, t_mono, .. } => (*asset, *t_mono),
        MarketEvent::Trade { trade, t_mono } => (trade.asset, *t_mono),
    }
}

impl Replay {
    /// A harness with the given OFI/flow window (nanoseconds on the monotonic clock).
    pub fn new(ofi_window: u64) -> Self {
        Self {
            ofi_window,
            assets: BTreeMap::new(),
        }
    }

    /// Fold one event into the affected instrument's substrate and snapshot its features. A
    /// snapshot reseeds the book and OFI; a BBO refreshes the touch; a trade folds CVD; a
    /// funding update refreshes the context. Own-order/fill events carry no market feature and
    /// produce a plain snapshot of current state.
    pub fn observe(&mut self, event: &MarketEvent) -> FeatureRow {
        let (asset, t) = key(event);
        let state = self.assets.entry(asset).or_default();
        match event {
            MarketEvent::L2Snapshot { bids, asks, .. } => {
                state.book.apply_snapshot(bids, asks);
                state
                    .ofi
                    .reseed(state.book.best_bid(), state.book.best_ask());
            }
            MarketEvent::Bbo { bid, ask, .. } => {
                state.book.apply_bbo(*bid, *ask);
                state
                    .ofi
                    .update(state.book.best_bid(), state.book.best_ask(), t);
            }
            MarketEvent::Trade { trade, .. } => {
                state.cvd.update(trade.aggressor, trade.exec.qty(), t);
            }
            MarketEvent::FundingCtx {
                oracle,
                mark,
                funding,
                ..
            } => {
                state.funding = Some(FundingCtx::new(*oracle, *mark, *funding));
            }
            MarketEvent::OwnOrderUpdate { .. } | MarketEvent::OwnFill { .. } => {}
        }
        state.row(asset, t, self.ofi_window)
    }

    /// Replay an entire source into a feature trajectory.
    pub fn run<S>(&mut self, source: &mut S) -> Vec<FeatureRow>
    where
        S: MarketDataSource,
    {
        let mut rows = Vec::new();
        while let Some(event) = source.poll() {
            rows.push(self.observe(&event));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal_source::JournalSource;
    use base::{Exec, Level, Price, Qty, Side, WallMs};
    use record::{
        AssetCtxRecord, BboRecord, JournalWriter, L2SnapshotRecord, SegmentHeader, Stamps,
        TradeRecord, kind,
    };

    fn lvl(px: i64, sz: i64) -> Level {
        Level::new(Price::from_mantissa(px), Qty::from_mantissa(sz))
    }

    fn stamps(mono: u64) -> Stamps {
        Stamps::new(MonoInstant(mono), WallMs(mono), None)
    }

    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w =
            JournalWriter::create(&mut buf, SegmentHeader::new(MonoInstant(1_000), WallMs(0)))
                .unwrap();
        let snap = L2SnapshotRecord::new(
            stamps(1_001),
            AssetId::new(0),
            vec![lvl(10_000_000_000, 300_000_000)],
            vec![lvl(10_050_000_000, 200_000_000)],
        );
        w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        let trade = TradeRecord::new(
            stamps(1_002),
            AssetId::new(0),
            Side::Bid,
            Exec::new(
                Price::from_mantissa(10_050_000_000),
                Qty::from_mantissa(150_000_000),
            ),
        );
        w.append(kind::TRADE, 1, &trade.encode()).unwrap();
        let bbo = BboRecord::new(
            stamps(1_003),
            AssetId::new(0),
            Some(lvl(10_010_000_000, 100_000_000)),
            Some(lvl(10_050_000_000, 100_000_000)),
        );
        w.append(kind::BBO, 1, &bbo.encode()).unwrap();
        let ctx = AssetCtxRecord::new(
            stamps(1_004),
            AssetId::new(0),
            Price::from_mantissa(10_025_000_000),
            Price::from_mantissa(10_030_000_000),
            1_250,
        );
        w.append(kind::ASSET_CTX, 1, &ctx.encode()).unwrap();
        w.flush().unwrap();
        buf
    }

    fn replay(buf: &[u8]) -> Vec<FeatureRow> {
        let mut source = JournalSource::open(buf).unwrap();
        Replay::new(u64::MAX).run(&mut source)
    }

    #[test]
    fn replay_is_deterministic_bit_for_bit() {
        let buf = journal();
        let a = replay(&buf);
        let b = replay(&buf);
        assert_eq!(a.len(), 4);
        assert!(
            a.iter().zip(&b).all(|(x, y)| x.parity_eq(y, 0.0)),
            "two replays of one session diverged — a parity bug"
        );
    }

    #[test]
    fn trajectory_tracks_the_substrate_through_the_session() {
        let rows = replay(&journal());
        // Snapshot seeds the book: imbalance 3/(3+2), microprice 0.6·100.5 + 0.4·100.0.
        assert!((rows[0].imbalance.unwrap() - 0.6).abs() <= 1e-9);
        assert!((rows[0].microprice.unwrap() - 100.3).abs() <= 1e-9);
        assert_eq!(rows[0].cvd, 0.0);
        // A buy-aggressor trade of 1.5 lifts CVD.
        assert!((rows[1].cvd - 1.5).abs() <= 1e-9);
        // Funding context arrives on the last event.
        assert_eq!(rows[3].oracle, Some(Price::from_mantissa(10_025_000_000)));
        assert_eq!(rows[3].mark, Some(Price::from_mantissa(10_030_000_000)));
    }
}
