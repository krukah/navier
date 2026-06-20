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
            {"coin":"SOL","side":"B","px":"142.1","sz":"3.0","time":1},
            {"coin":"SOL","side":"A","px":"142.0","sz":"1.0","time":2}]}"#;
        let Inbound::Trades(trades) = parse_message(text).unwrap() else {
            panic!("expected a trades frame");
        };
        assert_eq!(trades.len(), 2);
        assert_eq!(trades[1].side, "A");
    }

    #[test]
    fn parses_an_asset_ctx_frame() {
        let text = r#"{"channel":"activeAssetCtx","data":{"coin":"BTC",
            "ctx":{"funding":"0.0000125","oraclePx":"62500.0","markPx":"62501.0","openInterest":"1000.0"}}}"#;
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
