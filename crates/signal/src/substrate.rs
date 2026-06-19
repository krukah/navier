//! The signal substrate: per-instrument accumulators folded into [`Features`] (SIGNALS §1).

use std::collections::BTreeMap;

use base::{AssetId, Exec, Level, MonoInstant, Notional, Price, SCALE_DECIMALS, Side};
use book::Book;

use crate::cvd::Cvd;
use crate::depth_imbalance::DepthImbalance;
use crate::ewma_vol::EwmaVol;
use crate::exp_decay::ExpDecay;
use crate::fair::Fair;
use crate::features::Features;
use crate::funding_ctx::FundingCtx;
use crate::horizon::Horizon;
use crate::multi_ofi::MultiOfi;
use crate::sigma::Sigma;
use crate::standard_normal::StandardNormal;
use crate::vpin::Vpin;

/// The injected signal parameters (SIGNALS §10 dev/paper priors). `Copy` so the substrate can
/// seed each new instrument's accumulators from it without lifetime friction.
#[derive(Clone, Copy, Debug)]
pub struct SubstrateConfig {
    /// Depth `L` for the multi-level features.
    pub levels: u8,
    /// Exponential weight decay `ρ` for the multi-level features.
    pub rho: f64,
    /// VPIN volume-bucket size (notional).
    pub vpin_bucket: Notional,
    /// VPIN rolling window in buckets (`n`).
    pub vpin_window: u8,
    /// σ EWMA half-lives (nanoseconds) for `Quote` / `Risk` / `Carry`.
    pub halflives: [u64; 3],
    /// Trailing window (nanoseconds) for the multi-level OFI read.
    pub ofi_window: u64,
}

impl Default for SubstrateConfig {
    fn default() -> Self {
        const S: u64 = 1_000_000_000;
        Self {
            levels: 5,
            rho: 0.5,
            vpin_bucket: Notional::from_mantissa(50_000 * 10i128.pow(SCALE_DECIMALS)),
            vpin_window: 50,
            halflives: [10 * S, 60 * S, 1800 * S],
            ofi_window: 10 * S,
        }
    }
}

/// One instrument's accumulator bundle.
struct AssetSignals {
    book: Book,
    cvd: Cvd,
    ofi: MultiOfi<ExpDecay>,
    vpin: Vpin<StandardNormal>,
    sigma: Sigma<EwmaVol>,
    funding: Option<FundingCtx>,
}

impl AssetSignals {
    fn new(config: SubstrateConfig) -> Self {
        let [q, r, c] = config.halflives;
        Self {
            book: Book::new(),
            cvd: Cvd::new(),
            ofi: MultiOfi::new(config.levels, ExpDecay::new(config.rho)),
            vpin: Vpin::new(config.vpin_bucket, config.vpin_window, StandardNormal),
            sigma: Sigma::ewma(q, r, c),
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
pub struct Substrate {
    config: SubstrateConfig,
    assets: BTreeMap<AssetId, AssetSignals>,
}

impl Substrate {
    /// A substrate with the given signal config.
    pub fn new(config: SubstrateConfig) -> Self {
        Self {
            config,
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
        let depth = DepthImbalance::new(self.config.levels, ExpDecay::new(self.config.rho));
        let window = self.config.ofi_window;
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

    fn signals(&mut self, asset: AssetId) -> &mut AssetSignals {
        let config = self.config;
        self.assets
            .entry(asset)
            .or_insert_with(|| AssetSignals::new(config))
    }
}

impl AssetSignals {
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
        sub.apply_snapshot(BTC, &[lvl(100.0, 3.0)], &[lvl(100.5, 2.0)], MonoInstant(1));
        sub.apply_trade(
            BTC,
            Side::Bid,
            Exec::new(lvl(100.5, 1.5).price(), lvl(100.5, 1.5).qty()),
            MonoInstant(2),
        );
        sub.apply_funding(
            BTC,
            Price::from_mantissa(10_025_000_000),
            Price::from_mantissa(10_030_000_000),
            1_250,
        );
        let (fair, features) = sub.materialize(MonoInstant(3));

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
    fn unseen_asset_has_no_book() {
        let sub = Substrate::new(SubstrateConfig::default());
        assert!(sub.book(BTC).is_none());
    }
}
