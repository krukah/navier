//! The replay-parity harness: a recorded session → the signal substrate → a feature trajectory.

use base::{AssetId, Level, MonoInstant};
use book::Book;
use signal::{
    CDF, EwmaVol, ExpDecay, Fair, Funding, Horizon, LevelWeights, Normal, Substrate, SubstrateConfig, VolEstimator,
};
use venue::{MarketDataSource, MarketEvent};

use crate::replay::{FeatureRow, SnapshotFold, Stamped};

/// Drives a recorded `MarketEvent` stream through the shared signal [`Substrate`] (the **same**
/// book/accumulator code the live engine folds events into), emitting one [`FeatureRow`] per
/// event. Two replays of one session (or live vs sim) must agree under [`FeatureRow::parity_eq`];
/// folding through one `Substrate` makes live==sim structural, not coincidental.
pub struct Replay<W = ExpDecay, C = Normal, E = EwmaVol> {
    substrate: Substrate<W, C, E>,
    fold: SnapshotFold,
}

impl<W, C, E> Replay<W, C, E> {
    const fn fold(&self) -> SnapshotFold {
        self.fold
    }

    fn fold_mut(&mut self) -> &mut SnapshotFold {
        &mut self.fold
    }

    const fn substrate(&self) -> &Substrate<W, C, E> {
        &self.substrate
    }

    fn substrate_mut(&mut self) -> &mut Substrate<W, C, E> {
        &mut self.substrate
    }
}

impl Default for Replay<ExpDecay, Normal, EwmaVol> {
    fn default() -> Self {
        Self::new()
    }
}

impl Replay<ExpDecay, Normal, EwmaVol> {
    /// A harness with the default signal config and policy families.
    pub fn new() -> Self {
        Self::with_config(SubstrateConfig::default())
    }

    /// A harness with an explicit signal config (windows, weights, half-lives),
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
    /// depth-weight, σ-estimator, or VPIN-classification family behind its seam.
    pub fn with_substrate(substrate: Substrate<W, C, E>) -> Self {
        Self {
            substrate,
            fold: SnapshotFold::default(),
        }
    }

    /// Set how full snapshots fold into OFI (default [`SnapshotFold::Reseed`]); use
    /// [`SnapshotFold::Update`] for a snapshot-stream source.
    #[must_use]
    pub fn fold_snapshots(mut self, fold: SnapshotFold) -> Self {
        *self.fold_mut() = fold;
        self
    }

    /// Fold one event into the substrate and snapshot the affected instrument's features.
    /// Own-order/fill events carry no market feature and produce a plain snapshot of state.
    pub fn observe(&mut self, event: &MarketEvent) -> FeatureRow {
        let (asset, t) = event.key();
        match event {
            MarketEvent::L2Snapshot { bids, asks, .. } => match self.fold() {
                SnapshotFold::Reseed => self.substrate_mut().apply_snapshot(asset, bids, asks, t),
                SnapshotFold::Update => self.substrate_mut().apply_book(asset, bids, asks, t),
            },
            MarketEvent::Bbo { bid, ask, .. } => self.substrate_mut().apply_bbo(asset, *bid, *ask, t),
            MarketEvent::Trade { trade, .. } => {
                self.substrate_mut()
                    .apply_trade(asset, trade.aggressor(), trade.exec(), t);
            }
            MarketEvent::FundingCtx {
                oracle, mark, funding, ..
            } => self.substrate_mut().apply_funding(asset, *oracle, *mark, *funding),
            MarketEvent::OwnOrderUpdate { .. } | MarketEvent::OwnFill { .. } => {}
        }
        self.row(asset, t)
    }

    /// Materialize the substrate at time `t` and project the row for `asset`.
    fn row(&mut self, asset: AssetId, t: MonoInstant) -> FeatureRow {
        let (fair, features) = self.substrate_mut().materialize(t);
        let i = asset.index() as usize;
        let f = fair.get(i).copied().unwrap_or_else(|| Fair::from_book(&Book::new()));
        let d = features.get(i).copied().unwrap_or_default();
        let touch = self.substrate().book(asset);
        FeatureRow::new(
            t,
            asset,
            touch.and_then(Book::best_bid).map(Level::price),
            touch.and_then(Book::best_ask).map(Level::price),
            f.mid(),
            f.spread(),
            f.imbalance(),
            f.microprice(),
            d.depth_imbalance(),
            d.cvd(),
            d.ofi(),
            d.vpin(),
            [d.sigma(Horizon::Quote), d.sigma(Horizon::Risk), d.sigma(Horizon::Carry)],
            d.funding().as_ref().map(Funding::oracle),
            d.funding().as_ref().map(Funding::mark),
        )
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
