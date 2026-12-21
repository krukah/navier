use std::collections::BTreeMap;

use base::{AssetId, Exec, Level, MonoInstant, Pxx, Side};
use book::Book;

use crate::features::Features;
use crate::signals::DepthImbalance;
use crate::signals::Fair;
use crate::stats::CDF;
use crate::stats::EwmaVol;
use crate::stats::ExpDecay;
use crate::stats::LevelWeights;
use crate::stats::Normal;
use crate::stats::VolEstimator;

use super::asset::AssetSignals;
use super::config::SubstrateConfig;

/// The signal substrate: owns per-instrument books and accumulators, folds the market stream
/// into them, and materializes the per-tick [`Fair`] + [`Features`] buffers a `Snapshot`
/// borrows. The engine and `sim` both drive the same `apply_*` calls, so live and replay fold
/// signals through **one** implementation. Materialize still allocates per-tick scratch.
pub struct Substrate<W = ExpDecay, C = Normal, E = EwmaVol> {
    config: SubstrateConfig,
    weights: W,
    cdf: C,
    estimators: [E; 3],
    assets: BTreeMap<AssetId, AssetSignals<W, C, E>>,
}

impl<W, C, E> Substrate<W, C, E> {
    const fn cdf(&self) -> &C {
        &self.cdf
    }

    const fn config(&self) -> &SubstrateConfig {
        &self.config
    }

    const fn estimators(&self) -> &[E; 3] {
        &self.estimators
    }

    const fn weights(&self) -> &W {
        &self.weights
    }
}

impl Substrate<ExpDecay, Normal, EwmaVol> {
    /// A substrate with the given signal config over the **default** policy families —
    /// [`ExpDecay`] depth weights, the [`Normal`] VPIN classifier, and per-horizon
    /// EWMA σ — built from the config priors (`rho`, half-lives). The generic
    /// [`Substrate::with_policies`] injects alternates behind the same seams.
    #[must_use]
    pub fn new(config: SubstrateConfig) -> Self {
        let [q, r, c] = config.halflives();
        Self::with_policies(
            ExpDecay::new(config.rho()),
            Normal,
            [EwmaVol::new(q), EwmaVol::new(r), EwmaVol::new(c)],
            config,
        )
    }
}

impl<W, C, E> Substrate<W, C, E>
where
    W: Clone + LevelWeights,
    C: Clone + CDF,
    E: Clone + VolEstimator,
{
    /// A substrate over explicit signal policy families — depth `weights`, the VPIN
    /// bulk-classification `cdf`, and the per-horizon σ `estimators` — each cloned into every
    /// instrument's bundle. [`Substrate::new`] picks the calibrated defaults.
    pub fn with_policies(weights: W, cdf: C, estimators: [E; 3], config: SubstrateConfig) -> Self {
        Self {
            config,
            weights,
            cdf,
            estimators,
            assets: BTreeMap::new(),
        }
    }

    /// Reseed `asset`'s book from a full L2 snapshot (the `isSnapshot` seed / resync), and
    /// reseed its OFI accumulator and sample σ on the new mid.
    pub fn apply_snapshot(&mut self, asset: AssetId, bids: &[Level], asks: &[Level], t: MonoInstant) {
        self.signals(asset).reseed(bids, asks, t);
    }

    /// Fold a full-depth book **update** from a snapshot-stream source (the `l2Book` archive),
    /// diffing it against the prior snapshot so OFI accumulates flow, where
    /// [`apply_snapshot`](Substrate::apply_snapshot) reseeds the baseline. Use it when
    /// consecutive snapshots *are* the event stream; the first update only seeds the prior.
    pub fn apply_book(&mut self, asset: AssetId, bids: &[Level], asks: &[Level], t: MonoInstant) {
        self.signals(asset).rebook(bids, asks, t);
    }

    /// Refresh `asset`'s touch from a BBO update; fold OFI and sample σ.
    pub fn apply_bbo(&mut self, asset: AssetId, bid: Option<Level>, ask: Option<Level>, t: MonoInstant) {
        self.signals(asset).touch(bid, ask, t);
    }

    /// Fold one public trade into `asset`'s CVD and VPIN (no book change).
    pub fn apply_trade(&mut self, asset: AssetId, aggressor: Side, exec: Exec, t: MonoInstant) {
        self.signals(asset).trade(aggressor, exec, t);
    }

    /// Update `asset`'s funding context (oracle and mark kept distinct).
    pub fn apply_funding(&mut self, asset: AssetId, oracle: Pxx, mark: Pxx, rate: i64) {
        self.signals(asset).fund(oracle, mark, rate);
    }

    /// The reconstructed book for `asset`, once seen.
    pub fn book(&self, asset: AssetId) -> Option<&Book> {
        self.by_asset().get(&asset).map(AssetSignals::book)
    }

    /// The instruments the substrate has seen, ascending — the universe to materialize/diff.
    pub fn assets(&self) -> impl Iterator<Item = AssetId> + '_ {
        self.by_asset().keys().copied()
    }

    const fn by_asset(&self) -> &BTreeMap<AssetId, AssetSignals<W, C, E>> {
        &self.assets
    }

    fn by_asset_mut(&mut self) -> &mut BTreeMap<AssetId, AssetSignals<W, C, E>> {
        &mut self.assets
    }

    /// Materialize the per-instrument `Fair` + `Features` buffers for tick time `now`, indexed
    /// by `AssetId` (gaps are degraded/neutral). Reads the windowed accumulators (`&mut`), so
    /// the result is a consistent immutable view for the `Snapshot` to borrow.
    pub fn materialize(&mut self, now: MonoInstant) -> (Vec<Fair>, Vec<Features>) {
        let len = self.assets().map(|a| a.index() as usize + 1).max().unwrap_or(0);
        let mut fair = vec![Fair::from_book(&Book::new()); len];
        let mut features = vec![Features::default(); len];
        let depth = DepthImbalance::new(self.config().levels(), self.weights().clone());
        let window = self.config().ofi_window();
        let Self { assets, config, .. } = self;
        for (asset, s) in assets {
            let i = asset.index() as usize;
            fair[i] = s.fair(config.microprice(*asset));
            features[i] = s.features(&depth, now, window);
        }
        (fair, features)
    }

    fn signals(&mut self, asset: AssetId) -> &mut AssetSignals<W, C, E> {
        let levels = self.config().levels();
        let bucket = self.config().vpin_bucket(asset);
        let window = self.config().vpin_window();
        let weights = self.weights().clone();
        let cdf = self.cdf().clone();
        let estimators = self.estimators().clone();
        self.by_asset_mut()
            .entry(asset)
            .or_insert_with(|| AssetSignals::new(weights, cdf, estimators, levels, bucket, window))
    }
}
