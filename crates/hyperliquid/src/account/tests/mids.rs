use crate::Info;

#[test]
fn parses_coin_mids() {
    let mids = Info::parse_mids(r#"{"ETH":"1581.2","BTC":"65000.0"}"#).unwrap();
    assert_eq!(mids["ETH"], 1581.2);
    assert_eq!(mids["BTC"], 65000.0);
    assert!(Info::parse_mids("{}").unwrap().is_empty());
}
