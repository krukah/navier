mod microprice_maker {
    use base::*;
    use book::Book;
    use signal::{Fair, Snapshot};

    use crate::tests::fixture::Fixture;
    use crate::{IntentBuf, Inventory, InventoryView, MicroPricer, MmParams, QuoteIntent, Strategy};

    const BTC: AssetId = AssetId::new(0);

    impl MicroPricer {
        /// 2 rungs/side, $1 to the touch, $1 step, 0.5 size, the given inventory skew.
        fn two_rung(skew: Pxx) -> Self {
            MicroPricer::new(
                StrategyId::new(1),
                vec![BTC],
                MmParams::new(Fixture::px(1.0), Fixture::px(1.0), 2, Fixture::qty(0.5), skew),
            )
        }

        /// The bid and ask prices quoted on a balanced book (microprice 100.0).
        fn ladder(&mut self, inv: &InventoryView<'_>) -> (Vec<Pxx>, Vec<Pxx>) {
            let mut book = Book::new();
            book.apply_snapshot(&[Fixture::lvl(100.0, 1.0)], &[Fixture::lvl(100.0, 1.0)]);
            let fair = [Fair::from_book(&book)];
            let snap = Snapshot::new(&fair, MonoInstant::new(0));
            let mut out = IntentBuf::new();
            self.on_features(&snap, inv, &mut out);
            let bids = out
                .iter()
                .filter(|q| q.side() == Side::Bid)
                .map(QuoteIntent::price)
                .collect();
            let asks = out
                .iter()
                .filter(|q| q.side() == Side::Ask)
                .map(QuoteIntent::price)
                .collect();
            (bids, asks)
        }
    }

    #[test]
    fn rests_a_symmetric_ladder_around_the_microprice() {
        let mut book = Book::new();
        book.apply_snapshot(&[Fixture::lvl(100.0, 1.0)], &[Fixture::lvl(100.0, 1.0)]); // balanced ⇒ microprice 100.0
        let fair = [Fair::from_book(&book)];
        let snap = Snapshot::new(&fair, MonoInstant::new(0));
        let inv = InventoryView::new(&[]);
        let mut out = IntentBuf::new();
        MicroPricer::two_rung(Fixture::px(0.0)).on_features(&snap, &inv, &mut out);

        // 2 rungs per side → 4 intents; bids at 99 and 98, asks at 101 and 102.
        assert_eq!(out.len(), 4);
        let bids: Vec<_> = out
            .iter()
            .filter(|q| q.side() == Side::Bid)
            .map(QuoteIntent::price)
            .collect();
        let asks: Vec<_> = out
            .iter()
            .filter(|q| q.side() == Side::Ask)
            .map(QuoteIntent::price)
            .collect();
        assert_eq!(bids, [Fixture::px(99.0), Fixture::px(98.0)]);
        assert_eq!(asks, [Fixture::px(101.0), Fixture::px(102.0)]);
        assert!(out.iter().all(|q| q.is_maker_only() && q.qty() == Fixture::qty(0.5)));
    }

    #[test]
    fn a_degraded_book_yields_no_quotes() {
        let fair = [Fair::from_book(&Book::new())]; // empty book ⇒ no microprice
        let snap = Snapshot::new(&fair, MonoInstant::new(0));
        let mut out = IntentBuf::new();
        MicroPricer::two_rung(Fixture::px(0.0)).on_features(&snap, &InventoryView::new(&[]), &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn quotes_only_enabled_assets() {
        let maker = MicroPricer::two_rung(Fixture::px(0.0));
        assert!(maker.enabled(BTC));
        assert!(!maker.enabled(AssetId::new(9)));
    }

    #[test]
    fn skew_zero_is_symmetric_regardless_of_inventory() {
        // With skew = 0 the inventory view is ignored: same ladder as the flat-inventory run.
        let held = [Inventory::new(SignedQty::new(Side::Bid, Fixture::qty(0.5)), None)];
        let (bids, asks) = MicroPricer::two_rung(Fixture::px(0.0)).ladder(&InventoryView::new(&held));
        assert_eq!(bids, [Fixture::px(99.0), Fixture::px(98.0)]);
        assert_eq!(asks, [Fixture::px(101.0), Fixture::px(102.0)]);
    }

    #[test]
    fn short_inventory_leans_the_ladder_up() {
        // q = −0.5, skew = $1/unit ⇒ r = 100 − 1·(−0.5) = 100.5: the whole ladder shifts up $0.50,
        // so bids buy back harder.
        let held = [Inventory::new(SignedQty::new(Side::Ask, Fixture::qty(0.5)), None)];
        let (bids, asks) = MicroPricer::two_rung(Fixture::px(1.0)).ladder(&InventoryView::new(&held));
        assert_eq!(bids, [Fixture::px(99.5), Fixture::px(98.5)]);
        assert_eq!(asks, [Fixture::px(101.5), Fixture::px(102.5)]);
    }

    #[test]
    fn long_inventory_leans_the_ladder_down() {
        // q = +0.5, skew = $1/unit ⇒ r = 100 − 1·0.5 = 99.5: the whole ladder shifts down $0.50,
        // so asks sell harder.
        let held = [Inventory::new(SignedQty::new(Side::Bid, Fixture::qty(0.5)), None)];
        let (bids, asks) = MicroPricer::two_rung(Fixture::px(1.0)).ladder(&InventoryView::new(&held));
        assert_eq!(bids, [Fixture::px(98.5), Fixture::px(97.5)]);
        assert_eq!(asks, [Fixture::px(100.5), Fixture::px(101.5)]);
    }
}
