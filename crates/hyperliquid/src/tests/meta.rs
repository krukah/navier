use base::AssetId;

use crate::parse_universe;

#[test]
fn parses_universe_with_indices_as_asset_ids() {
    let body = r#"{"universe":[
            {"name":"BTC","szDecimals":5,"maxLeverage":50,"onlyIsolated":false},
            {"name":"ETH","szDecimals":4,"maxLeverage":50},
            {"name":"SOL","szDecimals":2,"maxLeverage":20}],"marginTables":[]}"#;
    let universe = parse_universe(body).unwrap();
    assert_eq!(universe.len(), 3);
    assert_eq!(universe[0].asset(), AssetId::new(0));
    assert_eq!(universe[0].coin(), "BTC");
    assert_eq!(universe[0].sz_decimals(), 5);
    assert_eq!(universe[2].asset(), AssetId::new(2));
    assert_eq!(universe[2].coin(), "SOL");
    assert_eq!(universe[2].max_leverage(), 20);
}

#[test]
fn resolves_margin_tiers_by_table_id() {
    // BTC references table 1 (tiered); SOL has no table id → table 0 (flat).
    let body = r#"{"universe":[
            {"name":"BTC","szDecimals":5,"maxLeverage":40,"marginTableId":1},
            {"name":"SOL","szDecimals":2,"maxLeverage":20}],
        "marginTables":[
            [0,{"description":"","marginTiers":[{"lowerBound":"0","maxLeverage":20}]}],
            [1,{"description":"","marginTiers":[
                {"lowerBound":"0","maxLeverage":40},
                {"lowerBound":"10000000","maxLeverage":20}]}]]}"#;
    let universe = parse_universe(body).unwrap();
    let btc = &universe[0];
    assert_eq!(btc.margin_tiers().len(), 2);
    assert_eq!(
        btc.max_leverage_at(base::Notional::from_decimal("500000").unwrap()),
        40
    );
    assert_eq!(
        btc.max_leverage_at(base::Notional::from_decimal("10000000").unwrap()),
        20
    );
    // SOL maps to table 0.
    assert_eq!(universe[1].margin_tiers().len(), 1);
}

#[test]
fn rejects_non_meta_json() {
    assert!(parse_universe("{}").is_err());
    assert!(parse_universe("not json").is_err());
}
