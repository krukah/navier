use crate::{AssetId, Instrument, Notional};

fn sol() -> Instrument {
    // SOL-like: szDecimals = 2.
    Instrument::builder(AssetId::new(2), "SOL")
        .sz_decimals(2)
        .max_leverage(20)
        .build()
}

#[test]
fn notional_enforces_ten_dollar_minimum() {
    let i = sol();
    let price = i.price(100.0).nearest().unwrap();
    // 0.05 * 100 = $5 < $10 ⇒ rejected.
    let small = i.qty(0.05).nearest().unwrap();
    assert!(Notional::checked_order(price, small).is_err());
    // 0.2 * 100 = $20 ⇒ ok.
    let ok = i.qty(0.2).nearest().unwrap();
    let n = Notional::checked_order(price, ok).unwrap();
    assert!(n.qualifies());
    assert!((n.as_f64() - 20.0).abs() < 1e-6);
}
