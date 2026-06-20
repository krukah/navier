mod portfolio {
    use base::*;

    use crate::{Allocator, Budget, IntentBuf, Portfolio, QuoteIntent};

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn usd(v: f64) -> Notional {
        Notional::of(px(v), qty(1.0))
    }

    fn intent(src: u16, side: Side, price: f64, size: f64) -> QuoteIntent {
        QuoteIntent::new(
            StrategyId::new(src),
            AssetId::new(0),
            side,
            Exec::new(px(price), qty(size)),
        )
    }

    fn compose(intents: &[QuoteIntent], budget: Budget) -> TargetBook {
        let mut buf = IntentBuf::new();
        intents.iter().for_each(|i| buf.push(*i));
        Portfolio::default()
            .compose(&buf, &budget)
            .remove(&AssetId::new(0))
            .unwrap_or_default()
    }

    fn fat() -> Budget {
        Budget::new(8, usd(1_000_000.0))
    }

    #[test]
    fn same_side_same_price_intents_merge_their_size() {
        let book = compose(
            &[
                intent(1, Side::Bid, 100.0, 2.0),
                intent(2, Side::Bid, 100.0, 3.0),
                intent(1, Side::Bid, 99.0, 1.0),
            ],
            fat(),
        );
        assert_eq!(book.bids().len(), 2);
        assert_eq!(book.bids()[0], TargetLevel::new(px(100.0), qty(5.0), false)); // merged 2+3, best-first
        assert_eq!(book.bids()[1].price(), px(99.0));
    }

    #[test]
    fn opposing_intents_net_and_never_self_cross() {
        // Bid 100×3 vs ask 100×2 lock against ourselves → residual bid 100×1, no ask.
        let book = compose(
            &[
                intent(1, Side::Bid, 100.0, 3.0),
                intent(2, Side::Ask, 100.0, 2.0),
            ],
            fat(),
        );
        assert_eq!(book.bids(), [TargetLevel::new(px(100.0), qty(1.0), false)]);
        assert!(book.asks().is_empty());
        assert!(!book.is_self_crossing());
    }

    #[test]
    fn fully_opposing_region_collapses_to_no_quote() {
        let book = compose(
            &[
                intent(1, Side::Bid, 100.0, 2.0),
                intent(2, Side::Ask, 100.0, 2.0),
            ],
            fat(),
        );
        assert!(book.is_empty());
    }

    #[test]
    fn reduce_only_merges_only_when_every_contributor_is() {
        let mixed = compose(
            &[
                intent(1, Side::Bid, 100.0, 1.0).reduce_only(),
                intent(2, Side::Bid, 100.0, 1.0),
            ],
            fat(),
        );
        assert!(!mixed.bids()[0].is_reduce_only());
        let both = compose(
            &[
                intent(1, Side::Bid, 100.0, 1.0).reduce_only(),
                intent(2, Side::Bid, 100.0, 1.0).reduce_only(),
            ],
            fat(),
        );
        assert!(both.bids()[0].is_reduce_only());
    }

    #[test]
    fn budget_caps_levels_and_drops_sub_min_notional() {
        let capped = compose(
            &[
                intent(1, Side::Bid, 100.0, 1.0),
                intent(1, Side::Bid, 99.0, 1.0),
                intent(1, Side::Bid, 98.0, 1.0),
            ],
            Budget::new(2, usd(1_000_000.0)),
        );
        assert_eq!(capped.bids().len(), 2);
        assert_eq!(capped.bids()[0].price(), px(100.0));
        assert_eq!(capped.bids()[1].price(), px(99.0));
        let tiny = compose(&[intent(1, Side::Bid, 100.0, 0.05)], fat());
        assert!(tiny.is_empty());
    }

    #[test]
    fn taker_intents_are_excluded_from_the_maker_book() {
        let book = compose(&[intent(1, Side::Bid, 100.0, 1.0).taking()], fat());
        assert!(book.is_empty());
    }

    #[test]
    fn composition_is_order_independent() {
        let a = [
            intent(1, Side::Bid, 100.0, 2.0),
            intent(2, Side::Ask, 101.0, 1.0),
        ];
        let b = [
            intent(2, Side::Ask, 101.0, 1.0),
            intent(1, Side::Bid, 100.0, 2.0),
        ];
        assert_eq!(compose(&a, fat()), compose(&b, fat()));
    }
}
