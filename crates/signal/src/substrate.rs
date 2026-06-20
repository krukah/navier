//! The signal substrate: per-instrument accumulators folded into [`Features`] (SIGNALS §1).

use std::collections::BTreeMap;

use base::{AssetId, Exec, Level, MonoInstant, Notional, Price, SCALE_DECIMALS, Side};
use book::Book;

use crate::cdf::Cdf;
use crate::cvd::Cvd;
use crate::depth_imbalance::DepthImbalance;
use crate::ewma_vol::EwmaVol;
use crate::exp_decay::ExpDecay;
use crate::fair::Fair;
use crate::features::Features;
use crate::funding_ctx::FundingCtx;
use crate::horizon::Horizon;
use crate::level_weights::LevelWeights;
use crate::multi_ofi::MultiOfi;
use crate::sigma::Sigma;
use crate::standard_normal::StandardNormal;
use crate::vol_estimator::VolEstimator;
use crate::vpin::Vpin;

/// The injected signal parameters (SIGNALS §10 dev/paper priors), with **per-instrument**
/// overrides where calibration varies a parameter across the universe. Today that is the VPIN
/// volume bucket — turnover spans ~50× from majors to alts, so a flat bucket is wrong (per-
/// `AssetId` params, ADR-0005); `vpin_bucket(asset)` resolves the calibrated override or the
/// default. Global priors are accessor-read; fields are private (CONVENTIONS §10).
#[derive(Clone, Debug)]
pub struct SubstrateConfig {
    levels: u8,
    rho: f64,
    default_vpin_bucket: Notional,
    vpin_buckets: BTreeMap<AssetId, Notional>,
    vpin_window: u8,
    halflives: [u64; 3],
    ofi_window: u64,
}

impl Default for SubstrateConfig {
    fn default() -> Self {
        const S: u64 = 1_000_000_000;
        Self {
            levels: 5,
            rho: 0.5,
            default_vpin_bucket: Notional::from_mantissa(50_000 * 10i128.pow(SCALE_DECIMALS)),
            vpin_buckets: BTreeMap::new(),
            vpin_window: 50,
            halflives: [10 * S, 60 * S, 1800 * S],
            ofi_window: 10 * S,
        }
    }
}

impl SubstrateConfig {
    /// Set the calibrated VPIN bucket (notional) for one instrument (ELO daily/50, per-asset).
    pub fn with_vpin_bucket(mut self, asset: AssetId, bucket: Notional) -> Self {
        self.vpin_buckets.insert(asset, bucket);
        self
    }

    /// Override the depth `L` for the multi-level features.
    pub fn with_levels(mut self, levels: u8) -> Self {
        self.levels = levels;
        self
    }

    /// Override the exponential depth-weight decay `ρ`.
    pub fn with_rho(mut self, rho: f64) -> Self {
        self.rho = rho;
        self
    }

    /// Override the VPIN rolling window `n` (in buckets).
    pub fn with_vpin_window(mut self, window: u8) -> Self {
        self.vpin_window = window;
        self
    }

    /// Override the σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    pub fn with_halflives(mut self, halflives: [u64; 3]) -> Self {
        self.halflives = halflives;
        self
    }

    /// Override the trailing window (nanoseconds) for the multi-level OFI read.
    pub fn with_ofi_window(mut self, window: u64) -> Self {
        self.ofi_window = window;
        self
    }

    /// Depth `L` for the multi-level features.
    pub fn levels(&self) -> u8 {
        self.levels
    }

    /// Exponential depth-weight decay `ρ`.
    pub fn rho(&self) -> f64 {
        self.rho
    }

    /// The VPIN bucket (notional) for `asset` — the calibrated override, else the default.
    pub fn vpin_bucket(&self, asset: AssetId) -> Notional {
        self.vpin_buckets
            .get(&asset)
            .copied()
            .unwrap_or(self.default_vpin_bucket)
    }

    /// VPIN rolling window in buckets (`n`).
    pub fn vpin_window(&self) -> u8 {
        self.vpin_window
    }

    /// σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    pub fn halflives(&self) -> [u64; 3] {
        self.halflives
    }

    /// Trailing window (nanoseconds) for the multi-level OFI read.
    pub fn ofi_window(&self) -> u64 {
        self.ofi_window
    }
}

/// One instrument's accumulator bundle, generic over the signal policy families it folds
/// through — depth weights `W`, the VPIN bulk-classification distribution `C`, and the σ
/// estimator `E` — so each seam (CONVENTIONS §11) stays open up to here. The families are
/// cloned in from the [`Substrate`]'s prototypes: they are uniform across the universe (only
/// the VPIN bucket varies per instrument, ADR-0005), so a prototype clone == a fresh build.
struct AssetSignals<W, C, E> {
    book: Book,
    cvd: Cvd,
    ofi: MultiOfi<W>,
    vpin: Vpin<C>,
    sigma: Sigma<E>,
    funding: Option<FundingCtx>,
}

impl<W, C, E> AssetSignals<W, C, E>
where
    W: LevelWeights,
    C: Cdf,
    E: VolEstimator,
{
    fn new(
        weights: W,
        cdf: C,
        estimators: [E; 3],
        levels: u8,
        bucket: Notional,
        window: u8,
    ) -> Self {
        Self {
            book: Book::new(),
            cvd: Cvd::new(),
            ofi: MultiOfi::new(levels, weights),
            vpin: Vpin::new(bucket, window, cdf),
            sigma: Sigma::new(estimators),
            funding: None,
        }
    }
}

/// The signal substrate: owns per-instrument book reconstruction and the signal accumulators,
/// folds the normalized market stream into them, and materializes the per-tick [`Fair`] +
/// [`Features`] buffers a `FeatureSnapshot` borrows (SIGNALS §1). It is driven over `base`/
/// `book` types — the engine and `sim` both translate their `venue::MarketEvent` stream into
/// the same `apply_*` calls, so live and replay fold signals through **one** implementation
/// (the parity contract, ADR-0003). Allocates per-tick scratch on materialize for now;
/// steady-state buffer reuse is later runtime work.
pub struct Substrate<W = ExpDecay, C = StandardNormal, E = EwmaVol> {
    config: SubstrateConfig,
    weights: W,
    cdf: C,
    estimators: [E; 3],
    assets: BTreeMap<AssetId, AssetSignals<W, C, E>>,
}

impl Substrate<ExpDecay, StandardNormal, EwmaVol> {
    /// A substrate with the given signal config over the **default** policy families —
    /// [`ExpDecay`] depth weights, the [`StandardNormal`] VPIN classifier, and per-horizon
    /// EWMA σ — built from the config priors (`rho`, half-lives). The generic
    /// [`Substrate::with_policies`] injects alternates behind the same seams (CONVENTIONS §11).
    pub fn new(config: SubstrateConfig) -> Self {
        let [q, r, c] = config.halflives();
        Self::with_policies(
            ExpDecay::new(config.rho()),
            StandardNormal,
            [EwmaVol::new(q), EwmaVol::new(r), EwmaVol::new(c)],
            config,
        )
    }
}

impl<W, C, E> Substrate<W, C, E>
where
    W: LevelWeights + Clone,
    C: Cdf + Clone,
    E: VolEstimator + Clone,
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

    /// Update `asset`'s funding context (oracle/mark kept distinct, CLAUDE.md §5.5).
    pub fn apply_funding(&mut self, asset: AssetId, oracle: Price, mark: Price, rate: i64) {
        self.signals(asset).funding = Some(FundingCtx::new(oracle, mark, rate));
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
    /// the result is a consistent immutable view for the `FeatureSnapshot` to borrow.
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
        for (asset, s) in self.assets.iter_mut() {
            let i = asset.index() as usize;
            fair[i] = Fair::from_book(&s.book);
            features[i] = Features::default()
                .with_depth_imbalance(depth.of(&s.book))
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

impl<W, C, E> AssetSignals<W, C, E>
where
    E: VolEstimator,
{
    /// Sample σ on the current mid (sampling on mid, not microprice — SIGNALS §6.1).
    fn sample_vol(&mut self, t: MonoInstant) {
        if let Some(mid) = self.book.mid() {
            self.sigma.update(mid, t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Price, Qty};

    fn lvl(px: f64, sz: f64) -> Level {
        Level::new(
            Price::from_mantissa((px * 1e8) as i64),
            Qty::from_mantissa((sz * 1e8) as i64),
        )
    }

    const BTC: AssetId = AssetId::new(0);

    #[test]
    fn folds_a_session_into_the_feature_buffers() {
        let mut sub = Substrate::new(SubstrateConfig::default());
        sub.apply_snapshot(
            BTC,
            &[lvl(100.0, 3.0)],
            &[lvl(100.5, 2.0)],
            MonoInstant::new(1),
        );
        sub.apply_trade(
            BTC,
            Side::Bid,
            Exec::new(lvl(100.5, 1.5).price(), lvl(100.5, 1.5).qty()),
            MonoInstant::new(2),
        );
        sub.apply_funding(
            BTC,
            Price::from_mantissa(10_025_000_000),
            Price::from_mantissa(10_030_000_000),
            1_250,
        );
        let (fair, features) = sub.materialize(MonoInstant::new(3));

        // Closed-form: microprice of the seeded touch (0.6·100.5 + 0.4·100.0 = 100.3).
        assert!((fair[0].microprice().unwrap() - 100.3).abs() <= 1e-9);
        // Derived: a buy-aggressor trade of 1.5 lifts CVD; funding mark is carried.
        assert!((features[0].cvd() - 1.5).abs() <= 1e-9);
        assert_eq!(
            features[0].funding().unwrap().mark(),
            Price::from_mantissa(10_030_000_000)
        );
        // I^(L) over one bid/ask level reduces to the best-level imbalance (0.6).
        assert!((features[0].depth_imbalance().unwrap() - 0.6).abs() <= 1e-9);
    }

    #[test]
    fn apply_book_diffs_consecutive_snapshots_into_ofi() {
        let mut sub = Substrate::new(SubstrateConfig::default());
        // First snapshot only seeds the OFI baseline (contributes 0).
        sub.apply_book(
            BTC,
            &[lvl(100.0, 5.0)],
            &[lvl(101.0, 3.0)],
            MonoInstant::new(1),
        );
        let (_, f0) = sub.materialize(MonoInstant::new(1));
        assert!(f0[0].ofi().abs() <= 1e-9);
        // Next snapshot: best bid +3 at the same price ⇒ OFI flow +3 (vs apply_snapshot, which
        // would reseed and read 0).
        sub.apply_book(
            BTC,
            &[lvl(100.0, 8.0)],
            &[lvl(101.0, 3.0)],
            MonoInstant::new(2),
        );
        let (_, f1) = sub.materialize(MonoInstant::new(2));
        assert!((f1[0].ofi() - 3.0).abs() <= 1e-9);
    }

    #[test]
    fn unseen_asset_has_no_book() {
        let sub = Substrate::new(SubstrateConfig::default());
        assert!(sub.book(BTC).is_none());
    }

    #[test]
    fn vpin_bucket_is_per_asset_with_a_default_fallback() {
        let eth = AssetId::new(1);
        let big = Notional::from_mantissa(50_000_000 * 10i128.pow(SCALE_DECIMALS));
        let config = SubstrateConfig::default().with_vpin_bucket(BTC, big);
        assert_eq!(config.vpin_bucket(BTC), big); // calibrated override
        assert_eq!(
            config.vpin_bucket(eth),
            SubstrateConfig::default().vpin_bucket(eth)
        ); // default
    }
}
