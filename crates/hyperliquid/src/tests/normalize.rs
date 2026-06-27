use base::{AssetId, Cloid, MonoInstant, Oid, Pxx, Side, WallMs};
use book::Book;
use venue::MarketEvent;

use crate::{
    Inbound, NormalizeError, WsTrade, normalize_asset_ctx, normalize_book, normalize_order_updates,
    normalize_trades, normalize_user_fills, parse_message,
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
            hash: "0x01".into(),
            tid: 11,
            users: vec!["0xa".into(), "0xb".into()],
        },
        WsTrade {
            coin: "SOL".into(),
            side: "A".into(),
            px: "142.0".into(),
            sz: "1.0".into(),
            time: 2,
            hash: "0x02".into(),
            tid: 12,
            users: vec!["0xc".into(), "0xd".into()],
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
    // A complete `ctx` (deny_unknown_fields + all fields required) — shaped from a live testnet frame.
    let text = r#"{"channel":"activeAssetCtx","data":{"coin":"BTC",
            "ctx":{"funding":"0.0000125","oraclePx":"62500.0","markPx":"62501.0","midPx":"62500.5",
            "openInterest":"47.5","premium":"-0.0069","prevDayPx":"58529.0","dayBaseVlm":"20.5",
            "dayNtlVlm":"1225541.3","impactPxs":["62490.0","62511.0"]}}}"#;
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
        hash: "0x00".into(),
        tid: 0,
        users: vec!["0x0".into(), "0x1".into()],
    }];
    assert!(matches!(
        normalize_trades(&raw, AssetId::new(0), MonoInstant::new(0)),
        Err(NormalizeError::UnknownSide(_))
    ));
}

#[test]
fn user_fills_normalize_to_own_fills_skipping_unknown_coins() {
    // Complete fill elements (deny_unknown_fields + required fields) — shaped from a live frame.
    let text = r#"{"channel":"userFills","data":{"user":"0xabc","isSnapshot":false,"fills":[
        {"coin":"BTC","px":"50000","sz":"0.001","side":"B","fee":"0.025","feeToken":"USDC","closedPnl":"0.0","startPosition":"0.0","dir":"Open Long","crossed":false,"hash":"0xaa","tid":11,"oid":77,"cloid":"0x00000000000000000000000000000001","twapId":null,"time":1},
        {"coin":"DOGE","px":"0.1","sz":"5","side":"A","fee":"0.001","feeToken":"USDC","closedPnl":"0.0","startPosition":"0.0","dir":"Open Short","crossed":false,"hash":"0xbb","tid":12,"oid":78,"cloid":"0x00000000000000000000000000000002","twapId":null,"time":2}]}}"#;
    let Inbound::UserFills(data) = parse_message(text).unwrap() else {
        panic!("userFills")
    };
    let resolve = |coin: &str| (coin == "BTC").then(|| AssetId::new(0));
    let events = normalize_user_fills(&data, &resolve, MonoInstant::new(5)).unwrap();
    assert_eq!(events.len(), 1, "the DOGE fill is skipped (unknown coin)");
    let MarketEvent::OwnFill {
        asset,
        side,
        cloid,
        fee,
        ..
    } = events[0]
    else {
        panic!("OwnFill")
    };
    assert_eq!(asset, AssetId::new(0));
    assert_eq!(side, Side::Bid);
    assert_eq!(cloid, Cloid::new(1));
    assert_eq!(fee, base::Notional::from_mantissa(2_500_000)); // 0.025 * 1e8
}

#[test]
fn the_snapshot_backfill_is_skipped_not_replayed_as_live_fills() {
    let text = r#"{"channel":"userFills","data":{"user":"0xabc","isSnapshot":true,"fills":[
        {"coin":"BTC","px":"50000","sz":"0.001","side":"B","fee":"0.025","feeToken":"USDC","closedPnl":"0.0","startPosition":"0.0","dir":"Open Long","crossed":false,"hash":"0xaa","tid":11,"oid":77,"cloid":"0x00000000000000000000000000000001","twapId":null,"time":1}]}}"#;
    let Inbound::UserFills(data) = parse_message(text).unwrap() else {
        panic!("userFills")
    };
    let resolve = |coin: &str| (coin == "BTC").then(|| AssetId::new(0));
    let events = normalize_user_fills(&data, &resolve, MonoInstant::new(5)).unwrap();
    assert!(
        events.is_empty(),
        "the snapshot backfill must not become live OwnFills"
    );
}

#[test]
fn order_updates_normalize_to_oid_discovery_events() {
    let text = r#"{"channel":"orderUpdates","data":[{"order":{"coin":"BTC","oid":77,"cloid":"0x00000000000000000000000000000001"},"status":"open"}]}"#;
    let Inbound::OrderUpdates(orders) = parse_message(text).unwrap() else {
        panic!("orderUpdates")
    };
    let resolve = |coin: &str| (coin == "BTC").then(|| AssetId::new(0));
    let events = normalize_order_updates(&orders, &resolve, MonoInstant::new(5)).unwrap();
    let MarketEvent::OwnOrderUpdate { oid, cloid, .. } = events[0] else {
        panic!("OwnOrderUpdate")
    };
    assert_eq!(oid, Some(Oid::new(77)));
    assert_eq!(cloid, Cloid::new(1));
}
