use super::super::open_order::OpenOrder;

#[test]
fn parses_open_orders_to_coin_and_oid() {
    let body = r#"[
        {"coin":"ETH","side":"B","limitPx":"1622.0","sz":"0.01","oid":123},
        {"coin":"ETH","side":"A","limitPx":"1624.0","sz":"0.01","oid":456}
    ]"#;
    let o = OpenOrder::parse_list(body).unwrap();
    assert_eq!(o.len(), 2);
    assert_eq!(o[0].coin(), "ETH");
    assert_eq!(o[0].oid(), 123);
    assert_eq!(o[1].oid(), 456);
    assert!(OpenOrder::parse_list("[]").unwrap().is_empty());
}
