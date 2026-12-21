use std::collections::BTreeMap;

use base::{AssetId, Exec, Level, MonoInstant, Pxx, Side};
use book::Book;

use crate::features::Features;
use crate::funding::Funding;
use crate::signals::DepthImbalance;
use crate::signals::Fair;
use crate::stats::CDF;
use crate::stats::EwmaVol;
use crate::stats::ExpDecay;
use crate::stats::Horizon;
use crate::stats::LevelWeights;
use crate::stats::Normal;
use crate::stats::VolEstimator;

use super::asset::AssetSignals;
use super::config::SubstrateConfig;

/// The signal substrate: owns per-instrument book reconstruction and the signal accumulators,
/// folds the normalized market stream into them, and materializes the per-tick [`Fair`] +
/// [`Features`] buffers a `Snapshot` borrows (SIGNALS §1). It is driven over `base`/
/// `book` types — the engine and `sim` both translate their `venue::MarketEvent` stream into
/// the same `apply_*` calls, so live and replay fold signals through **one** implementation
/// (the parity contract, ADR-0003). Allocates per-tick scratch on materialize for now;
/// steady-state buffer reuse is later runtime work.
pub struct Substrate<W = ExpDecay, C = Normal, E = EwmaVol> {
    config: SubstrateConfig,
    weights: W,
    cdf: C,
    estimators: [E; 3],
    assets: BTreeMap<AssetId, AssetSignals<W, C, E>>,
}

impl Substrate<ExpDecay, Normal, EwmaVol> {
    /// A substrate with the given signal config over the **default** policy families —
    /// [`ExpDecay`] depth weights, the [`Normal`] VPIN classifier, and per-horizon
    /// EWMA σ — built from the config priors (`rho`, half-lives). The generic
    /// [`Substrate::with_policies`] injects alternates behind the same seams (CONVENTIONS §11).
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
    /// reseed its OFI accumulator and sample σ on the new mid (SIGNALS §9.1).
    pub fn apply_snapshot(
        &mut self,
        asset: AssetId,
        bids: &[Level],
        asks: &[Level],
        t: MonoInstant,
    ) {
        let s = self.signals(asset);
        s.book.apply_snapshot(bids, asks);
        s.ofi.reseed(s.book.bids(), s.book.asks());
        s.sample_vol(t);
    }

    /// Fold a full-depth book **update** from a snapshot-stream source (the historical `l2Book`
    /// archive, RESEARCH §1.5): reconstruct the book and **diff** it against the prior snapshot so
    /// multi-level OFI accumulates flow (SIGNALS §4.2), rather than reseeding the baseline as
    /// [`apply_snapshot`](Substrate::apply_snapshot) does for an `isSnapshot`/resync. The first
    /// update after construction only seeds the prior (contributes 0). Use this when consecutive
    /// snapshots *are* the event stream and there is no separate BBO/diff feed.
    pub fn apply_book(&mut self, asset: AssetId, bids: &[Level], asks: &[Level], t: MonoInstant) {
        let s = self.signals(asset);
        s.book.apply_snapshot(bids, asks);
        s.ofi.update(s.book.bids(), s.book.asks(), t);
        s.sample_vol(t);
    }

    /// Refresh `asset`'s touch from a BBO update; fold OFI and sample σ.
    pub fn apply_bbo(
        &mut self,
        asset: AssetId,
        bid: Option<Level>,
        ask: Option<Level>,
        t: MonoInstant,
    ) {
        let s = self.signals(asset);
        s.book.apply_bbo(bid, ask);
        s.ofi.update(s.book.bids(), s.book.asks(), t);
        s.sample_vol(t);
    }

    /// Fold one public trade into `asset`'s CVD and VPIN (no book change).
    pub fn apply_trade(&mut self, asset: AssetId, aggressor: Side, exec: Exec, t: MonoInstant) {
        let s = self.signals(asset);
        s.cvd.update(aggressor, exec.qty(), t);
        s.vpin.update(exec.price(), exec.qty());
    }

    /// Update `asset`'s funding context (oracle/mark kept distinct, HYPERLIQUID §8).
    pub fn apply_funding(&mut self, asset: AssetId, oracle: Pxx, mark: Pxx, rate: i64) {
        self.signals(asset).funding = Some(Funding::new(oracle, mark, rate));
    }

    /// The reconstructed book for `asset`, once seen.
    pub fn book(&self, asset: AssetId) -> Option<&Book> {
        self.assets.get(&asset).map(|s| &s.book)
    }

    /// The instruments the substrate has seen, ascending — the universe to materialize/diff.
    pub fn assets(&self) -> impl Iterator<Item = AssetId> + '_ {
        self.assets.keys().copied()
    }

    /// Materialize the per-instrument `Fair` + `Features` buffers for tick time `now`, indexed
    /// by `AssetId` (gaps are degraded/neutral). Reads the windowed accumulators (`&mut`), so
    /// the result is a consistent immutable view for the `Snapshot` to borrow.
    pub fn materialize(&mut self, now: MonoInstant) -> (Vec<Fair>, Vec<Features>) {
        let len = self
            .assets
            .keys()
            .map(|a| a.index() as usize + 1)
            .max()
            .unwrap_or(0);
        let mut fair = vec![Fair::from_book(&Book::new()); len];
        let mut features = vec![Features::default(); len];
        let depth = DepthImbalance::new(self.config.levels(), self.weights.clone());
        let window = self.config.ofi_window();
        let config = &self.config;
        for (asset, s) in self.assets.iter_mut() {
            let i = asset.index() as usize;
            fair[i] = Fair::with_micro(&s.book, config.microprice(*asset));
            features[i] = Features::default()
                .with_torque(depth.of(&s.book))
                .with_ofi(s.ofi.ofi(now, window))
                .with_cvd(s.cvd.cvd())
                .with_vpin(s.vpin.vpin())
                .with_sigma([
                    s.sigma.sigma(Horizon::Quote),
                    s.sigma.sigma(Horizon::Risk),
                    s.sigma.sigma(Horizon::Carry),
                ])
                .with_funding(s.funding);
        }
        (fair, features)
    }

    fn signals(&mut self, asset: AssetId) -> &mut AssetSignals<W, C, E> {
        let levels = self.config.levels();
        let bucket = self.config.vpin_bucket(asset);
        let window = self.config.vpin_window();
        let weights = self.weights.clone();
        let cdf = self.cdf.clone();
        let estimators = self.estimators.clone();
        self.assets
            .entry(asset)
            .or_insert_with(|| AssetSignals::new(weights, cdf, estimators, levels, bucket, window))
    }
}
