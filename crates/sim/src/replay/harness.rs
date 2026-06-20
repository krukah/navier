//! The replay-parity harness: a recorded session → the signal substrate → a feature
//! trajectory (RESEARCH §4, CONVENTIONS §6).

use base::{AssetId, MonoInstant};
use book::Book;
use signal::{
    CDF, EwmaVol, ExpDecay, Fair, Horizon, LevelWeights, Normal, Substrate, SubstrateConfig,
    VolEstimator,
};
use venue::{MarketDataSource, MarketEvent};

use crate::replay::FeatureRow;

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
pub struct Replay<W = ExpDecay, C = Normal, E = EwmaVol> {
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

impl Default for Replay<ExpDecay, Normal, EwmaVol> {
    fn default() -> Self {
        Self::new()
    }
}

impl Replay<ExpDecay, Normal, EwmaVol> {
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
    C: CDF + Clone,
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
