mod portfolio {
    use base::*;

    use crate::tests::fixture::Fixture;
    use crate::{Allocator, Budget, IntentBuf, Portfolio, QuoteIntent};

    impl Portfolio {
        fn book(intents: &[QuoteIntent], budget: Budget) -> TargetBook {
            let mut buf = IntentBuf::new();
            for i in intents {
                buf.push(*i);
            }
            Portfolio::default()
                .compose(&buf, &budget)
                .remove(&AssetId::new(0))
                .unwrap_or_default()
        }
    }

    impl Budget {
        fn fat() -> Self {
            Budget::new(8, Fixture::usd(1_000_000.0))
        }
    }

    #[test]
    fn same_side_same_price_intents_merge_their_size() {
        let book = Portfolio::book(
            &[
                Fixture::intent(1, Side::Bid, 100.0, 2.0),
                Fixture::intent(2, Side::Bid, 100.0, 3.0),
                Fixture::intent(1, Side::Bid, 99.0, 1.0),
            ],
            Budget::fat(),
        );
        assert_eq!(book.bids().len(), 2);
        assert_eq!(book.bids()[0], TargetLevel::new(Fixture::px(100.0), Fixture::qty(5.0), false)); // merged 2+3, best-first
        assert_eq!(book.bids()[1].price(), Fixture::px(99.0));
    }

    #[test]
    fn opposing_intents_net_and_never_self_cross() {
        // Bid 100×3 vs ask 100×2 lock against ourselves → residual bid 100×1, no ask.
        let book = Portfolio::book(
            &[
                Fixture::intent(1, Side::Bid, 100.0, 3.0),
                Fixture::intent(2, Side::Ask, 100.0, 2.0),
            ],
            Budget::fat(),
        );
        assert_eq!(book.bids(), [TargetLevel::new(Fixture::px(100.0), Fixture::qty(1.0), false)]);
        assert!(book.asks().is_empty());
        assert!(!book.is_self_crossing());
    }

    #[test]
    fn fully_opposing_region_collapses_to_no_quote() {
        let book = Portfolio::book(
            &[
                Fixture::intent(1, Side::Bid, 100.0, 2.0),
                Fixture::intent(2, Side::Ask, 100.0, 2.0),
            ],
            Budget::fat(),
        );
        assert!(book.is_empty());
    }

    #[test]
    fn reduce_only_merges_only_when_every_contributor_is() {
        let mixed = Portfolio::book(
            &[
                Fixture::intent(1, Side::Bid, 100.0, 1.0).reduce_only(),
                Fixture::intent(2, Side::Bid, 100.0, 1.0),
            ],
            Budget::fat(),
        );
        assert!(!mixed.bids()[0].is_reduce_only());
        let both = Portfolio::book(
            &[
                Fixture::intent(1, Side::Bid, 100.0, 1.0).reduce_only(),
                Fixture::intent(2, Side::Bid, 100.0, 1.0).reduce_only(),
            ],
            Budget::fat(),
        );
        assert!(both.bids()[0].is_reduce_only());
    }

    #[test]
    fn budget_caps_levels_and_drops_sub_min_notional() {
        let capped = Portfolio::book(
            &[
                Fixture::intent(1, Side::Bid, 100.0, 1.0),
                Fixture::intent(1, Side::Bid, 99.0, 1.0),
                Fixture::intent(1, Side::Bid, 98.0, 1.0),
            ],
            Budget::new(2, Fixture::usd(1_000_000.0)),
        );
        assert_eq!(capped.bids().len(), 2);
        assert_eq!(capped.bids()[0].price(), Fixture::px(100.0));
        assert_eq!(capped.bids()[1].price(), Fixture::px(99.0));
        let tiny = Portfolio::book(&[Fixture::intent(1, Side::Bid, 100.0, 0.05)], Budget::fat());
        assert!(tiny.is_empty());
    }

    #[test]
    fn taker_intents_are_excluded_from_the_maker_book() {
        let book = Portfolio::book(&[Fixture::intent(1, Side::Bid, 100.0, 1.0).taking()], Budget::fat());
        assert!(book.is_empty());
    }

    #[test]
    fn composition_is_order_independent() {
        let a = [
            Fixture::intent(1, Side::Bid, 100.0, 2.0),
            Fixture::intent(2, Side::Ask, 101.0, 1.0),
        ];
        let b = [
            Fixture::intent(2, Side::Ask, 101.0, 1.0),
            Fixture::intent(1, Side::Bid, 100.0, 2.0),
        ];
        assert_eq!(Portfolio::book(&a, Budget::fat()), Portfolio::book(&b, Budget::fat()));
    }
}
