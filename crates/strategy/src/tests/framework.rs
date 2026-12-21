mod intent_buf {
    use base::*;

    use crate::tests::fixture::Fixture;
    use crate::{IntentBuf, QuoteIntent};

    #[test]
    fn clear_empties_contents_and_the_buffer_is_reusable() {
        let mut buf = IntentBuf::with_capacity(8);
        buf.push(Fixture::bid(100, 1));
        buf.push(Fixture::bid(101, 1));
        assert_eq!(buf.len(), 2);
        buf.clear();
        assert!(buf.is_empty());
        // Reusable across the tick boundary: appends resume into the same buffer.
        buf.push(Fixture::bid(102, 1));
        assert_eq!(buf.as_slice().iter().map(QuoteIntent::price).collect::<Vec<_>>(), [Pxx::from_mantissa(102)]);
    }
}

mod quote_intent {
    use base::*;

    use crate::Urgency;
    use crate::tests::fixture::Fixture;

    #[test]
    fn defaults_to_a_passive_maker_quote() {
        let q = Fixture::bid(100, 5);
        assert!(q.is_maker_only());
        assert!(!q.is_reduce_only());
        assert_eq!(q.urgency(), Urgency::Normal);
        assert_eq!(q.price(), Pxx::from_mantissa(100));
    }

    #[test]
    fn builders_flip_only_their_own_field() {
        let q = Fixture::bid(100, 5)
            .taking()
            .reduce_only()
            .with_urgency(Urgency::Urgent);
        assert!(!q.is_maker_only());
        assert!(q.is_reduce_only());
        assert_eq!(q.urgency(), Urgency::Urgent);
        assert_eq!(q.side(), Side::Bid); // untouched
    }
}

mod strategy {
    use base::*;
    use book::Book;
    use signal::{Fair, Snapshot};

    use crate::tests::fixture::Fixture;
    use crate::{IntentBuf, InventoryView, QuoteIntent, Strategy};

    const ASSET: AssetId = AssetId::new(0);

    /// A throwaway strategy proving the trait composes with the substrate: one maker bid at
    /// the microprice, flat target inventory.
    struct AnchorQuoter {
        size: Qty,
    }

    impl AnchorQuoter {
        const fn size(&self) -> Qty {
            self.size
        }
    }

    impl Strategy for AnchorQuoter {
        type Params = ();

        fn id(&self) -> StrategyId {
            StrategyId::new(7)
        }

        fn enabled(&self, _: AssetId) -> bool {
            true
        }

        fn on_features(&mut self, snap: &Snapshot<'_>, _: &InventoryView<'_>, out: &mut IntentBuf) {
            if let Some(micro) = snap.microprice(ASSET) {
                let price = Fixture::px(micro);
                out.push(QuoteIntent::new(self.id(), ASSET, Side::Bid, Exec::new(price, self.size())));
            }
        }

        fn target_inventory(&self, _: &Snapshot<'_>, _: AssetId) -> SignedQty {
            SignedQty::zero()
        }

        fn reload(&mut self, (): ()) {}
    }

    #[test]
    fn strategy_quotes_around_the_snapshot_microprice() {
        let mut book = Book::new();
        book.apply_snapshot(&[Fixture::lvl(100.0, 3.0)], &[Fixture::lvl(100.5, 2.0)]);
        let fair = [Fair::from_book(&book)];
        let snap = Snapshot::new(&fair, MonoInstant::new(1));
        let inv = InventoryView::new(&[]);
        let mut out = IntentBuf::new();

        let mut quoter = AnchorQuoter {
            size: Qty::from_mantissa(100_000_000),
        };
        quoter.on_features(&snap, &inv, &mut out);

        assert_eq!(out.len(), 1);
        let intent = out.iter().next().unwrap();
        // Microprice of the seed book is 100.3 (0.6·100.5 + 0.4·100.0).
        assert_eq!(intent.price(), Pxx::from_mantissa(10_030_000_000));
        assert!(intent.is_maker_only());
        assert_eq!(quoter.target_inventory(&snap, ASSET), SignedQty::zero());
    }
}
