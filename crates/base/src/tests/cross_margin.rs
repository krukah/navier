use crate::{CrossMargin, Side};

#[test]
fn mmf_is_half_initial_margin_at_max_leverage() {
    assert!((CrossMargin::new(50).maintenance_fraction() - 0.01).abs() < 1e-12);
    assert!((CrossMargin::new(20).maintenance_fraction() - 0.025).abs() < 1e-12);
    assert_eq!(CrossMargin::new(0).maintenance_fraction(), 0.0);
}

#[test]
fn maintenance_margin_scales_with_notional() {
    // 1 BTC at $100k, 50x → MMF 0.01 → $1000 maintenance.
    assert!((CrossMargin::new(50).maintenance(100_000.0) - 1_000.0).abs() < 1e-9);
}

#[test]
fn long_liquidation_price_is_below_entry() {
    // Long 1 BTC @ 100k, 50x: liq = 100000 − 4000/(1 − 0.01).
    let liq = CrossMargin::new(50)
        .liquidation_price(100_000.0, Side::Bid, 1.0, 4_000.0)
        .unwrap();
    assert!((liq - (100_000.0 - 4_000.0 / 0.99)).abs() < 1e-6);
    assert!(liq < 100_000.0);
}

#[test]
fn short_liquidation_price_is_above_entry() {
    // Short 1 BTC @ 100k, 50x: liq = 100000 + 4000/(1 + 0.01).
    let liq = CrossMargin::new(50)
        .liquidation_price(100_000.0, Side::Ask, 1.0, 4_000.0)
        .unwrap();
    assert!((liq - (100_000.0 + 4_000.0 / 1.01)).abs() < 1e-6);
    assert!(liq > 100_000.0);
}

#[test]
fn flat_position_has_no_liquidation() {
    assert_eq!(CrossMargin::new(50).liquidation_price(100_000.0, Side::Bid, 0.0, 4_000.0), None);
    assert_eq!(CrossMargin::liquidation_distance(0.0, 95_000.0), None);
}

#[test]
fn distance_is_fractional_gap() {
    let d = CrossMargin::liquidation_distance(100_000.0, 95_000.0).unwrap();
    assert!((d - 0.05).abs() < 1e-12);
}
