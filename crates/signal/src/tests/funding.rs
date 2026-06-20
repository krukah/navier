use base::Pxx;

use crate::Funding;

fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

#[test]
fn carries_oracle_mark_and_hourly_rate() {
    // The reference fixture's asset-ctx: oracle 100.25, mark 100.30, +0.0000125/hr.
    let ctx = Funding::new(px(100.25), px(100.30), 1_250);
    assert_eq!(ctx.oracle(), px(100.25));
    assert_eq!(ctx.mark(), px(100.30));
    assert!((ctx.rate() - 0.0000125).abs() <= 1e-12);
    assert!(ctx.longs_pay_shorts());
}

#[test]
fn negative_rate_means_shorts_pay_longs() {
    let ctx = Funding::new(px(50.0), px(50.0), -2_000);
    assert!(!ctx.longs_pay_shorts());
    assert!((ctx.rate() + 0.00002).abs() <= 1e-12);
}
