use super::super::state::AccountState;

#[test]
fn parses_margin_and_positions() {
    let body = r#"{
        "marginSummary": {"accountValue": "999.09", "totalMarginUsed": "20.0", "totalNtlPos": "400.0"},
        "crossMaintenanceMarginUsed": "10.0",
        "withdrawable": "991.65",
        "assetPositions": [
            {"position": {
                "coin": "ETH", "szi": "-0.0434", "unrealizedPnl": "0.104",
                "entryPx": "2400.0", "positionValue": "104.0", "liquidationPx": "4800.0",
                "leverage": {"type": "cross", "value": 20}, "maxLeverage": 25
            }}
        ]
    }"#;
    let s = AccountState::parse(body).unwrap();
    assert_eq!(s.account_value(), 999.09);
    assert_eq!(s.withdrawable(), 991.65);
    assert_eq!(s.maintenance_margin(), 10.0);
    assert_eq!(s.total_ntl_pos(), 400.0);
    assert!((s.margin_ratio() - 10.0 / 999.09).abs() < 1e-9);
    assert!((s.effective_leverage() - 400.0 / 999.09).abs() < 1e-9);
    assert_eq!(s.positions().len(), 1);
    let p = &s.positions()[0];
    assert_eq!(p.coin(), "ETH");
    assert_eq!(p.szi(), -0.0434);
    assert_eq!(p.unrealized_pnl(), 0.104);
    assert_eq!(p.entry_px(), 2400.0);
    assert_eq!(p.liquidation_px(), Some(4800.0));
    assert_eq!(p.leverage(), 20.0);
    assert_eq!(p.max_leverage(), 25.0);
}

#[test]
fn tolerates_missing_margin_fields() {
    // Older / minimal shape — must still parse (REST clearinghouseState stays tolerant).
    let body = r#"{
        "marginSummary": {"accountValue": "1000"},
        "withdrawable": "1000",
        "assetPositions": [
            {"position": {"coin": "ETH", "szi": "-0.0434", "unrealizedPnl": "0.104"}}
        ]
    }"#;
    let s = AccountState::parse(body).unwrap();
    assert_eq!(s.maintenance_margin(), 0.0);
    assert_eq!(s.margin_ratio(), 0.0_f64.max(0.0));
    let p = &s.positions()[0];
    assert_eq!(p.liquidation_px(), None);
    assert_eq!(p.liquidation_distance(), None);
}

#[test]
fn flat_account_has_no_positions() {
    let body = r#"{"marginSummary":{"accountValue":"1000"},"withdrawable":"1000","assetPositions":[]}"#;
    let s = AccountState::parse(body).unwrap();
    assert!(s.positions().is_empty());
    assert_eq!(s.account_value(), 1000.0);
    assert_eq!(s.effective_leverage(), 0.0);
}
