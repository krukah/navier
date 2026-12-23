use super::lake::*;
use crate::data::Record;
use crate::data::Rows;
use crate::data::Stream;

#[test]
fn dt_utc_matches_known_dates() {
    assert_eq!(Rows::dt_utc(0), "1970-01-01");
    assert_eq!(Rows::dt_utc(1_700_000_000_000), "2023-11-14");
}

#[test]
fn transcode_round_trips_the_reference_lake() {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../research/fixtures");
    let recs = Record::load(format!("{fixtures}/reference.journal")).unwrap();
    let lake = Lake::new(std::env::temp_dir().join(format!("navier-lake-test-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(lake.dir());
    let symbols = vec!["BTC".to_string()];
    // A 3×3 snapshot (6 level rows) + 1 trade + 1 BBO + 1 asset-ctx ⇒ 4 non-empty parts,
    // all asset=BTC, dt=2023-11-14.
    let parts = lake.transcode(&recs, &symbols).unwrap();
    assert_eq!(parts, 4);
    let trades = lake.scan(Stream::Trades, Some("BTC"), None).unwrap().collect().unwrap();
    assert_eq!(trades.height(), 1);
    assert_eq!(trades.column("asset").unwrap().str().unwrap().get(0), Some("BTC"));
    let px = trades.column("px").unwrap().f64().unwrap().get(0).unwrap();
    assert!((px - 100.5).abs() < 1e-9);
    let l2 = lake.scan(Stream::L2, None, None).unwrap().collect().unwrap();
    assert_eq!(l2.height(), 6);
    std::fs::remove_dir_all(lake.dir()).ok();
}
