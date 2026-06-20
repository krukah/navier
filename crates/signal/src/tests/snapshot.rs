use book::Book;

use base::{AssetId, Level, MonoInstant, Pxx, Qty};

use crate::{Fair, Features, Horizon, Snapshot};

fn lvl(px: f64, sz: f64) -> Level {
    Level::new(
        Pxx::from_mantissa((px * 1e8) as i64),
        Qty::from_mantissa((sz * 1e8) as i64),
    )
}

fn fairs() -> Vec<Fair> {
    // AssetId 0: a healthy two-sided book; AssetId 1: empty (degraded).
    let mut book = Book::new();
    book.apply_snapshot(&[lvl(100.0, 3.0)], &[lvl(100.5, 2.0)]);
    vec![Fair::from_book(&book), Fair::from_book(&Book::new())]
}

#[test]
fn projects_features_keyed_by_asset() {
    let fairs = fairs();
    let snap = Snapshot::new(&fairs, MonoInstant::new(7));
    assert_eq!(snap.t_engine(), MonoInstant::new(7));
    assert_eq!(snap.mid(AssetId::new(0)), Some(100.25));
    assert_eq!(snap.imbalance(AssetId::new(0)), Some(0.6));
    assert_eq!(snap.microprice(AssetId::new(0)), Some(100.3));
    assert!(!snap.is_degraded(AssetId::new(0)));
}

#[test]
fn degraded_and_out_of_range_assets_have_no_fair_value() {
    let fairs = fairs();
    let snap = Snapshot::new(&fairs, MonoInstant::new(0));
    // AssetId 1 is empty; AssetId 9 is outside the buffer. Both read as degraded.
    assert!(snap.is_degraded(AssetId::new(1)));
    assert!(snap.is_degraded(AssetId::new(9)));
    assert_eq!(snap.mid(AssetId::new(9)), None);
    assert_eq!(snap.microprice(AssetId::new(1)), None);
}

#[test]
fn derived_signals_read_neutral_until_attached_then_project() {
    let fairs = fairs();
    let bare = Snapshot::new(&fairs, MonoInstant::new(0));
    // Closed-form-only view: derived accessors are neutral.
    assert_eq!(bare.ofi(AssetId::new(0)), 0.0);
    assert_eq!(bare.vpin(AssetId::new(0)), None);
    assert_eq!(bare.sigma(AssetId::new(0), Horizon::Quote), None);

    let features = [Features::default()
        .with_ofi(1.5)
        .with_vpin(Some(0.4))
        .with_sigma([Some(2.0), None, None])
        .with_torque(Some(0.55))];
    let snap = Snapshot::new(&fairs, MonoInstant::new(0)).with_features(&features);
    assert_eq!(snap.ofi(AssetId::new(0)), 1.5);
    assert_eq!(snap.vpin(AssetId::new(0)), Some(0.4));
    assert_eq!(snap.sigma(AssetId::new(0), Horizon::Quote), Some(2.0));
    assert_eq!(snap.sigma(AssetId::new(0), Horizon::Risk), None);
    assert_eq!(snap.imbalance_multi(AssetId::new(0)), Some(0.55));
    // Asset 0 has features; asset 1 (no features entry) reads neutral.
    assert_eq!(snap.ofi(AssetId::new(1)), 0.0);
}
