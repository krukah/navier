use crate::Funding;
use crate::tests::fixture::Fixture;

#[test]
fn carries_oracle_mark_and_hourly_rate() {
    // The reference fixture's asset-ctx: oracle 100.25, mark 100.30, +0.000_012_5/hr.
    let ctx = Funding::new(Fixture::px(100.25), Fixture::px(100.30), 1_250);
    assert_eq!(ctx.oracle(), Fixture::px(100.25));
    assert_eq!(ctx.mark(), Fixture::px(100.30));
    assert!((ctx.rate() - 0.000_012_5).abs() <= 1e-12);
    assert!(ctx.longs_pay_shorts());
}

#[test]
fn negative_rate_means_shorts_pay_longs() {
    let ctx = Funding::new(Fixture::px(50.0), Fixture::px(50.0), -2_000);
    assert!(!ctx.longs_pay_shorts());
    assert!((ctx.rate() + 0.00002).abs() <= 1e-12);
}
