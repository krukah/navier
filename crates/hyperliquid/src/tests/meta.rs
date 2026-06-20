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
fn rejects_non_meta_json() {
    assert!(parse_universe("{}").is_err());
    assert!(parse_universe("not json").is_err());
}
