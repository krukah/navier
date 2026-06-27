mod envelope {
    use crate::{Inbound, parse_message};

    #[test]
    fn parses_an_l2book_frame() {
        let text = r#"{"channel":"l2Book","data":{"coin":"BTC","time":1700000000000,
            "levels":[[{"px":"104250.0","sz":"1.5","n":3}],[{"px":"104251.0","sz":"2.0","n":1}]]}}"#;
        let Inbound::Book(book) = parse_message(text).unwrap() else {
            panic!("expected a book frame");
        };
        assert_eq!(book.coin, "BTC");
        assert_eq!(book.levels[0][0].px, "104250.0");
        assert_eq!(book.levels[1][0].sz, "2.0");
    }

    #[test]
    fn parses_a_one_sided_bbo() {
        let text = r#"{"channel":"bbo","data":{"coin":"ETH","time":1,
            "bbo":[{"px":"3000.0","sz":"5.0","n":2},null]}}"#;
        let Inbound::Bbo(bbo) = parse_message(text).unwrap() else {
            panic!("expected a bbo frame");
        };
        assert!(bbo.bbo[0].is_some());
        assert!(bbo.bbo[1].is_none());
    }

    #[test]
    fn parses_a_trades_batch() {
        let text = r#"{"channel":"trades","data":[
            {"coin":"SOL","side":"B","px":"142.1","sz":"3.0","time":1,"hash":"0x01","tid":11,"users":["0xa","0xb"]},
            {"coin":"SOL","side":"A","px":"142.0","sz":"1.0","time":2,"hash":"0x02","tid":12,"users":["0xc","0xd"]}]}"#;
        let Inbound::Trades(trades) = parse_message(text).unwrap() else {
            panic!("expected a trades frame");
        };
        assert_eq!(trades.len(), 2);
        assert_eq!(trades[1].side, "A");
    }

    #[test]
    fn parses_an_asset_ctx_frame() {
        let text = r#"{"channel":"activeAssetCtx","data":{"coin":"BTC",
            "ctx":{"funding":"0.0000125","oraclePx":"62500.0","markPx":"62501.0","midPx":"62500.5",
            "openInterest":"1000.0","premium":"-0.0069","prevDayPx":"58529.0","dayBaseVlm":"20.5",
            "dayNtlVlm":"1225541.3","impactPxs":["62490.0","62511.0"]}}}"#;
        let Inbound::AssetCtx(ctx) = parse_message(text).unwrap() else {
            panic!("expected an asset-ctx frame");
        };
        assert_eq!(ctx.coin, "BTC");
        assert_eq!(ctx.ctx.oracle_px, "62500.0");
    }

    #[test]
    fn unknown_channels_are_other() {
        let text = r#"{"channel":"subscriptionResponse","data":{"whatever":1}}"#;
        assert_eq!(parse_message(text).unwrap(), Inbound::Other);
    }
}

mod subscribe {
    use crate::{subscribe_bbo, subscribe_l2book, subscribe_trades};

    #[test]
    fn l2book_subscription_matches_the_wire_envelope() {
        assert_eq!(
            subscribe_l2book("BTC"),
            r#"{"method":"subscribe","subscription":{"type":"l2Book","coin":"BTC"}}"#
        );
    }

    #[test]
    fn channels_carry_their_type_and_coin() {
        assert!(subscribe_bbo("ETH").contains(r#""type":"bbo""#));
        assert!(subscribe_trades("SOL").contains(r#""coin":"SOL""#));
    }
}

mod user_channels {
    use crate::{Inbound, parse_message, subscribe_order_updates, subscribe_user_fills};

    #[test]
    fn parses_a_user_fills_frame() {
        let text = r#"{"channel":"userFills","data":{"user":"0xabc","isSnapshot":true,
            "fills":[{"coin":"BTC","px":"50000","sz":"0.001","side":"B","fee":"0.025","feeToken":"USDC","closedPnl":"0.0","startPosition":"0.0","dir":"Open Long","crossed":false,"hash":"0xaa","tid":11,"oid":77,"cloid":"0x00000000000000000000000000000001","twapId":null,"time":1}]}}"#;
        let Inbound::UserFills(data) = parse_message(text).unwrap() else {
            panic!("expected a userFills frame");
        };
        assert!(data.is_snapshot);
        assert_eq!(data.fills.len(), 1);
        assert_eq!(
            data.fills[0].cloid.as_deref(),
            Some("0x00000000000000000000000000000001")
        );
    }

    #[test]
    fn parses_an_order_updates_frame() {
        let text = r#"{"channel":"orderUpdates","data":[{"order":{"coin":"BTC","oid":77,"cloid":"0x00000000000000000000000000000001"},"status":"open"}]}"#;
        let Inbound::OrderUpdates(orders) = parse_message(text).unwrap() else {
            panic!("expected an orderUpdates frame");
        };
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].order.oid, 77);
        assert_eq!(orders[0].status, "open");
    }

    #[test]
    fn user_subscriptions_key_by_address_not_coin() {
        assert!(subscribe_user_fills("0xabc").contains(r#""type":"userFills""#));
        assert!(subscribe_user_fills("0xabc").contains(r#""user":"0xabc""#));
        assert!(subscribe_order_updates("0xabc").contains(r#""type":"orderUpdates""#));
    }
}
