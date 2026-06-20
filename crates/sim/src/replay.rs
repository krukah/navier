//! The replay-parity harness: a recorded session → the signal substrate → a feature
//! trajectory (RESEARCH §4, CONVENTIONS §6).

use base::{AssetId, MonoInstant};
use book::Book;
use signal::{
    Cdf, EwmaVol, ExpDecay, Fair, Horizon, LevelWeights, StandardNormal, Substrate,
    SubstrateConfig, VolEstimator,
};
use venue::{MarketDataSource, MarketEvent};

use crate::feature_row::FeatureRow;

/// How a full L2 snapshot folds into the OFI accumulator.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SnapshotFold {
    /// Treat each snapshot as an `isSnapshot`/resync — reseed the OFI baseline (no flow). The
    /// live/recorded default: flow accrues from the BBO updates between snapshots.
    #[default]
    Reseed,
    /// Treat consecutive snapshots as book updates — diff them so multi-level OFI accumulates.
    /// For snapshot-stream sources with no separate BBO/diff feed (the historical `l2Book`
    /// archive, RESEARCH §1.5).
    Update,
}

/// Drives a recorded `MarketEvent` stream through the shared signal [`Substrate`] — the
/// **same** book/accumulator code the live engine folds events into — emitting one
/// [`FeatureRow`] per event. The trajectory is the parity artifact: two replays of one
/// session (or a live vs sim run) must produce row sequences that agree under
/// [`FeatureRow::parity_eq`] — exact for fixed-point, within `ε_sig` for floats (RESEARCH §4.2).
/// Folding through one `Substrate` is what makes live==sim structural, not coincidental.
pub struct Replay<W = ExpDecay, C = StandardNormal, E = EwmaVol> {
    substrate: Substrate<W, C, E>,
    fold: SnapshotFold,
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

impl Default for Replay<ExpDecay, StandardNormal, EwmaVol> {
    fn default() -> Self {
        Self::new()
    }
}

impl Replay<ExpDecay, StandardNormal, EwmaVol> {
    /// A harness with the default signal config and policy families (SIGNALS §10 priors).
    pub fn new() -> Self {
        Self::with_config(SubstrateConfig::default())
    }

    /// A harness with an explicit signal config (windows, weights, half-lives — SIGNALS §10),
    /// over the default policy families.
    pub fn with_config(config: SubstrateConfig) -> Self {
        Self {
            substrate: Substrate::new(config),
            fold: SnapshotFold::default(),
        }
    }
}

impl<W, C, E> Replay<W, C, E>
where
    W: LevelWeights + Clone,
    C: Cdf + Clone,
    E: VolEstimator + Clone,
{
    /// A harness over an explicit signal [`Substrate`] — the research entry point for swapping a
    /// depth-weight, σ-estimator, or VPIN-classification family behind its seam (CONVENTIONS §11).
    pub fn with_substrate(substrate: Substrate<W, C, E>) -> Self {
        Self {
            substrate,
            fold: SnapshotFold::default(),
        }
    }

    /// Set how full snapshots fold into OFI (default [`SnapshotFold::Reseed`]); use
    /// [`SnapshotFold::Update`] for a snapshot-stream source (RESEARCH §1.5).
    pub fn fold_snapshots(mut self, fold: SnapshotFold) -> Self {
        self.fold = fold;
        self
    }

    /// Fold one event into the substrate and snapshot the affected instrument's features.
    /// Own-order/fill events carry no market feature and produce a plain snapshot of state.
    pub fn observe(&mut self, event: &MarketEvent) -> FeatureRow {
        let (asset, t) = key(event);
        match event {
            MarketEvent::L2Snapshot { bids, asks, .. } => match self.fold {
                SnapshotFold::Reseed => self.substrate.apply_snapshot(asset, bids, asks, t),
                SnapshotFold::Update => self.substrate.apply_book(asset, bids, asks, t),
            },
            MarketEvent::Bbo { bid, ask, .. } => self.substrate.apply_bbo(asset, *bid, *ask, t),
            MarketEvent::Trade { trade, .. } => {
                self.substrate
                    .apply_trade(trade.asset, trade.aggressor, trade.exec, t)
            }
            MarketEvent::FundingCtx {
                oracle,
                mark,
                funding,
                ..
            } => self
                .substrate
                .apply_funding(asset, *oracle, *mark, *funding),
            MarketEvent::OwnOrderUpdate { .. } | MarketEvent::OwnFill { .. } => {}
        }
        self.row(asset, t)
    }

    /// Materialize the substrate at time `t` and project the row for `asset`.
    fn row(&mut self, asset: AssetId, t: MonoInstant) -> FeatureRow {
        let (fair, features) = self.substrate.materialize(t);
        let i = asset.index() as usize;
        let f = fair
            .get(i)
            .copied()
            .unwrap_or_else(|| Fair::from_book(&Book::new()));
        let d = features.get(i).copied().unwrap_or_default();
        let touch = self.substrate.book(asset);
        FeatureRow {
            t_mono: t,
            asset,
            best_bid: touch.and_then(Book::best_bid).map(|l| l.price()),
            best_ask: touch.and_then(Book::best_ask).map(|l| l.price()),
            mid: f.mid(),
            spread: f.spread(),
            imbalance: f.imbalance(),
            microprice: f.microprice(),
            depth_imbalance: d.depth_imbalance(),
            cvd: d.cvd(),
            ofi: d.ofi(),
            vpin: d.vpin(),
            sigma: [
                d.sigma(Horizon::Quote),
                d.sigma(Horizon::Risk),
                d.sigma(Horizon::Carry),
            ],
            oracle: d.funding().map(|x| x.oracle()),
            mark: d.funding().map(|x| x.mark()),
        }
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
        Stamps::new(MonoInstant::new(mono), WallMs::new(mono), None)
    }

    fn journal() -> Vec<u8> {
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0)),
        )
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
        Replay::new().run(&mut source)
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
    fn update_fold_diffs_consecutive_snapshots_while_reseed_reads_no_flow() {
        // Two full snapshots; the best bid grows 3.0 → 8.0 at the same price (+5.0 of flow).
        let mut buf = Vec::new();
        let mut w = JournalWriter::create(
            &mut buf,
            SegmentHeader::new(MonoInstant::new(1_000), WallMs::new(0)),
        )
        .unwrap();
        for (t, bid_sz) in [(1_001, 300_000_000), (1_002, 800_000_000)] {
            let snap = L2SnapshotRecord::new(
                stamps(t),
                AssetId::new(0),
                vec![lvl(10_000_000_000, bid_sz)],
                vec![lvl(10_050_000_000, 200_000_000)],
            );
            w.append(kind::L2_SNAPSHOT, 1, &snap.encode()).unwrap();
        }
        w.flush().unwrap();
        // Update mode diffs the snapshots: the 2nd row carries +5.0 of OFI flow.
        let mut src = JournalSource::open(buf.as_slice()).unwrap();
        let update = Replay::new()
            .fold_snapshots(SnapshotFold::Update)
            .run(&mut src);
        assert!((update[1].ofi - 5.0).abs() <= 1e-9);
        // Reseed mode (the default) treats each snapshot as a baseline ⇒ no accumulated flow.
        let reseed = replay(&buf);
        assert_eq!(reseed[1].ofi, 0.0);
    }

    #[test]
    fn trajectory_tracks_the_substrate_through_the_session() {
        let rows = replay(&journal());
        // Snapshot seeds the book: imbalance 3/(3+2), microprice 0.6·100.5 + 0.4·100.0.
        assert!((rows[0].imbalance.unwrap() - 0.6).abs() <= 1e-9);
        assert!((rows[0].microprice.unwrap() - 100.3).abs() <= 1e-9);
        assert_eq!(rows[0].cvd, 0.0);
        // I^(L) over the single-level snapshot reduces to best-level I (0.6).
        assert!((rows[0].depth_imbalance.unwrap() - 0.6).abs() <= 1e-9);
        // A buy-aggressor trade of 1.5 lifts CVD.
        assert!((rows[1].cvd - 1.5).abs() <= 1e-9);
        // Funding context arrives on the last event.
        assert_eq!(rows[3].oracle, Some(Price::from_mantissa(10_025_000_000)));
        assert_eq!(rows[3].mark, Some(Price::from_mantissa(10_030_000_000)));
    }
}
