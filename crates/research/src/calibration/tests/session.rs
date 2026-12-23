use super::super::session::*;
use crate::data::Record;

#[test]
fn market_data_calibration_over_reference() {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
    let recs = Record::load(format!("{fixtures}/reference.journal")).unwrap();
    let report = Session::new(&recs).report();
    let assets = report["assets"].as_object().unwrap();
    assert_eq!(assets.keys().collect::<Vec<_>>(), ["0"]);
    let btc = &assets["0"];
    assert_eq!(btc["trade_count"].as_u64(), Some(1));
    assert!((btc["trade_notional_usd"].as_f64().unwrap() - 100.5).abs() < 1e-6);
    assert!(report["span_seconds"].as_f64().unwrap() > 0.0);
    assert!(btc["vpin_bucket_usd"].as_f64().unwrap() > 0.0);
    assert!(btc["mid_samples"].as_u64().unwrap() >= 2);
}
