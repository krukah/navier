use super::super::fills::FillTotals;

#[test]
fn totals_sum_fee_realized_and_notional() {
    let body = r#"[
        {"coin":"ETH","px":"2000","sz":"0.5","fee":"0.10","closedPnl":"1.5","side":"B"},
        {"coin":"ETH","px":"2100","sz":"0.5","fee":"-0.04","closedPnl":"-0.5"}
    ]"#;
    let t = FillTotals::parse(body).unwrap();
    assert_eq!(t.count(), 2);
    assert!((t.realized_pnl() - 1.0).abs() < 1e-9);
    assert!((t.fees() - 0.06).abs() < 1e-9);
    assert!((t.notional() - (2000.0 * 0.5 + 2100.0 * 0.5)).abs() < 1e-6);
}

#[test]
fn empty_fills_are_zero() {
    let t = FillTotals::parse("[]").unwrap();
    assert_eq!(t, FillTotals::default());
}
