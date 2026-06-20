use base::{AssetId, MonoInstant};
use book::Book;
use venue::MarketEvent;

use crate::archive_book_event;

#[test]
fn decodes_a_line_into_a_snapshot_reusing_live_normalization() {
    let line = r#"{"time":"2026-06-01T12:00:00","ver_num":42,"raw":{"channel":"l2Book",
            "data":{"coin":"BTC","time":1780315200000,
            "levels":[[{"px":"72454.0","sz":"43.0","n":366}],[{"px":"72455.0","sz":"0.5","n":1}]]}}}"#;
    let event = archive_book_event(line, AssetId::new(0)).unwrap();
    let MarketEvent::L2Snapshot {
        bids, asks, t_mono, ..
    } = event
    else {
        panic!("expected a snapshot");
    };
    assert_eq!(t_mono, MonoInstant::new(1780315200000 * 1_000_000)); // ms → ns
    let mut b = Book::new();
    b.apply_snapshot(&bids, &asks);
    assert_eq!(b.mid(), Some(72_454.5));
}

#[test]
fn a_malformed_line_is_an_error_not_a_panic() {
    assert!(archive_book_event("{not json", AssetId::new(0)).is_err());
    assert!(archive_book_event(r#"{"raw":{}}"#, AssetId::new(0)).is_err());
}
