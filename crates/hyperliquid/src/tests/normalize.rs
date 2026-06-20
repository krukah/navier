use base::{AssetId, MonoInstant, Pxx, Side, WallMs};
use book::Book;
use venue::MarketEvent;

use crate::{
    Inbound, NormalizeError, WsTrade, normalize_asset_ctx, normalize_book, normalize_trades,
    parse_message,
};

#[test]
fn book_frame_normalizes_and_reconstructs() {
    let text = r#"{"channel":"l2Book","data":{"coin":"BTC","time":1700000000000,
            "levels":[[{"px":"104250.0","sz":"1.5","n":3},{"px":"104249.0","sz":"4.0","n":2}],
                      [{"px":"104251.0","sz":"2.0","n":1},{"px":"104252.0","sz":"1.0","n":1}]]}}"#;
    let Inbound::Book(frame) = parse_message(text).unwrap() else {
        panic!("book")
    };
    let event = normalize_book(
        &frame,
        AssetId::new(0),
        MonoInstant::new(10),
        WallMs::new(1),
    )
    .unwrap();
    let MarketEvent::L2Snapshot { bids, asks, .. } = event else {
        panic!("snapshot")
    };
    let mut book = Book::new();
    book.apply_snapshot(&bids, &asks);
    assert_eq!(
        book.best_bid().unwrap().price(),
        Pxx::from_decimal_str("104250.0").unwrap()
    );
    assert_eq!(
        book.best_ask().unwrap().price(),
        Pxx::from_decimal_str("104251.0").unwrap()
    );
    assert_eq!(book.mid(), Some(104_250.5));
}

#[test]
fn trades_normalize_with_aggressor_side() {
    let raw = [
        WsTrade {
            coin: "SOL".into(),
            side: "B".into(),
            px: "142.1".into(),
            sz: "3.0".into(),
            time: 1,
        },
        WsTrade {
            coin: "SOL".into(),
            side: "A".into(),
            px: "142.0".into(),
            sz: "1.0".into(),
            time: 2,
        },
    ];
    let events = normalize_trades(&raw, AssetId::new(2), MonoInstant::new(5)).unwrap();
    let sides: Vec<_> = events
        .iter()
        .map(|e| match e {
            MarketEvent::Trade { trade, .. } => trade.aggressor,
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(sides, vec![Side::Bid, Side::Ask]);
}

#[test]
fn asset_ctx_normalizes_mark_oracle_funding() {
    let text = r#"{"channel":"activeAssetCtx","data":{"coin":"BTC",
            "ctx":{"funding":"0.0000125","oraclePx":"62500.0","markPx":"62501.0"}}}"#;
    let Inbound::AssetCtx(ctx) = parse_message(text).unwrap() else {
        panic!("asset ctx")
    };
    let event = normalize_asset_ctx(&ctx, AssetId::new(0), MonoInstant::new(3)).unwrap();
    let MarketEvent::FundingCtx {
        oracle,
        mark,
        funding,
        ..
    } = event
    else {
        panic!("funding")
    };
    assert_eq!(oracle, Pxx::from_decimal_str("62500.0").unwrap());
    assert_eq!(mark, Pxx::from_decimal_str("62501.0").unwrap());
    assert_eq!(funding, 1250); // 0.0000125 * 1e8
}

#[test]
fn unknown_trade_side_is_rejected() {
    let raw = [WsTrade {
        coin: "X".into(),
        side: "Z".into(),
        px: "1.0".into(),
        sz: "1.0".into(),
        time: 0,
    }];
    assert!(matches!(
        normalize_trades(&raw, AssetId::new(0), MonoInstant::new(0)),
        Err(NormalizeError::UnknownSide(_))
    ));
}
