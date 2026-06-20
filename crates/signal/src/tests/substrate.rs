use base::{AssetId, Exec, Level, MonoInstant, Notional, Pxx, Qty, SCALE_DECIMALS, Side};

use crate::{Substrate, SubstrateConfig};

fn lvl(px: f64, sz: f64) -> Level {
    Level::new(
        Pxx::from_mantissa((px * 1e8) as i64),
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
        Pxx::from_mantissa(10_025_000_000),
        Pxx::from_mantissa(10_030_000_000),
        1_250,
    );
    let (fair, features) = sub.materialize(MonoInstant::new(3));

    // Closed-form: microprice of the seeded touch (0.6·100.5 + 0.4·100.0 = 100.3).
    assert!((fair[0].microprice().unwrap() - 100.3).abs() <= 1e-9);
    // Derived: a buy-aggressor trade of 1.5 lifts CVD; funding mark is carried.
    assert!((features[0].cvd() - 1.5).abs() <= 1e-9);
    assert_eq!(
        features[0].funding().unwrap().mark(),
        Pxx::from_mantissa(10_030_000_000)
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
