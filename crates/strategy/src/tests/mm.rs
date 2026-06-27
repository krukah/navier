mod microprice_maker {
    use base::*;
    use book::Book;
    use signal::{Fair, Snapshot};

    use crate::{IntentBuf, Inventory, InventoryView, MicropriceMaker, MmParams, Strategy};

    const BTC: AssetId = AssetId::new(0);

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn lvl(price: f64, size: f64) -> Level {
        Level::new(px(price), qty(size))
    }

    fn maker() -> MicropriceMaker {
        maker_with(px(0.0))
    }

    fn maker_with(skew: Pxx) -> MicropriceMaker {
        // 2 rungs/side, $1 to the touch, $1 step, 0.5 size, configurable inventory skew.
        MicropriceMaker::new(
            StrategyId::new(1),
            vec![BTC],
            MmParams::new(px(1.0), px(1.0), 2, qty(0.5), skew),
        )
    }

    fn ladder(maker: &mut MicropriceMaker, inv: &InventoryView<'_>) -> (Vec<Pxx>, Vec<Pxx>) {
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 1.0)], &[lvl(100.0, 1.0)]); // balanced ⇒ microprice 100.0
        let fair = [Fair::from_book(&book)];
        let snap = Snapshot::new(&fair, MonoInstant::new(0));
        let mut out = IntentBuf::new();
        maker.on_features(&snap, inv, &mut out);
        let bids = out
            .iter()
            .filter(|q| q.side() == Side::Bid)
            .map(|q| q.price())
            .collect();
        let asks = out
            .iter()
            .filter(|q| q.side() == Side::Ask)
            .map(|q| q.price())
            .collect();
        (bids, asks)
    }

    #[test]
    fn rests_a_symmetric_ladder_around_the_microprice() {
        let mut book = Book::new();
        book.apply_snapshot(&[lvl(100.0, 1.0)], &[lvl(100.0, 1.0)]); // balanced ⇒ microprice 100.0
        let fair = [Fair::from_book(&book)];
        let snap = Snapshot::new(&fair, MonoInstant::new(0));
        let inv = InventoryView::new(&[]);
        let mut out = IntentBuf::new();
        maker().on_features(&snap, &inv, &mut out);

        // 2 rungs per side → 4 intents; bids at 99 and 98, asks at 101 and 102.
        assert_eq!(out.len(), 4);
        let bids: Vec<_> = out
            .iter()
            .filter(|q| q.side() == Side::Bid)
            .map(|q| q.price())
            .collect();
        let asks: Vec<_> = out
            .iter()
            .filter(|q| q.side() == Side::Ask)
            .map(|q| q.price())
            .collect();
        assert_eq!(bids, [px(99.0), px(98.0)]);
        assert_eq!(asks, [px(101.0), px(102.0)]);
        assert!(out.iter().all(|q| q.is_maker_only() && q.qty() == qty(0.5)));
    }

    #[test]
    fn a_degraded_book_yields_no_quotes() {
        let fair = [Fair::from_book(&Book::new())]; // empty book ⇒ no microprice
        let snap = Snapshot::new(&fair, MonoInstant::new(0));
        let mut out = IntentBuf::new();
        maker().on_features(&snap, &InventoryView::new(&[]), &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn quotes_only_enabled_assets() {
        let maker = maker();
        assert!(maker.enabled(BTC));
        assert!(!maker.enabled(AssetId::new(9)));
    }

    #[test]
    fn skew_zero_is_symmetric_regardless_of_inventory() {
        // With skew = 0 the inventory view is ignored: same ladder as the flat-inventory run.
        let held = [Inventory::new(SignedQty::new(Side::Bid, qty(0.5)), None)];
        let (bids, asks) = ladder(&mut maker(), &InventoryView::new(&held));
        assert_eq!(bids, [px(99.0), px(98.0)]);
        assert_eq!(asks, [px(101.0), px(102.0)]);
    }

    #[test]
    fn short_inventory_leans_the_ladder_up() {
        // q = −0.5, skew = $1/unit ⇒ r = 100 − 1·(−0.5) = 100.5: the whole ladder shifts up $0.50,
        // so bids buy back harder.
        let held = [Inventory::new(SignedQty::new(Side::Ask, qty(0.5)), None)];
        let (bids, asks) = ladder(&mut maker_with(px(1.0)), &InventoryView::new(&held));
        assert_eq!(bids, [px(99.5), px(98.5)]);
        assert_eq!(asks, [px(101.5), px(102.5)]);
    }

    #[test]
    fn long_inventory_leans_the_ladder_down() {
        // q = +0.5, skew = $1/unit ⇒ r = 100 − 1·0.5 = 99.5: the whole ladder shifts down $0.50,
        // so asks sell harder.
        let held = [Inventory::new(SignedQty::new(Side::Bid, qty(0.5)), None)];
        let (bids, asks) = ladder(&mut maker_with(px(1.0)), &InventoryView::new(&held));
        assert_eq!(bids, [px(98.5), px(97.5)]);
        assert_eq!(asks, [px(100.5), px(101.5)]);
    }
}
