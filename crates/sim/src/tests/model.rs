mod fees {
    use crate::tests::fixture::Fx;
    use crate::{FeeModel, Fees};

    #[test]
    fn maker_rebate_is_negative_taker_fee_is_positive() {
        // 2.0 bps maker rebate, 3.5 bps taker fee, on a $200 fill.
        let fees = Fees::new(-0.0002, 0.00035);
        assert!((fees.maker_fee(Fx::exec(100.0, 2.0)) - (-0.04)).abs() <= 1e-9); // 200 · −0.0002
        assert!((fees.taker_fee(Fx::exec(100.0, 2.0)) - 0.07).abs() <= 1e-9); // 200 · 0.00035
    }
}

mod funding {
    use base::{Side, SignedQty};

    use crate::Funding;
    use crate::tests::fixture::Fx;

    #[test]
    fn longs_pay_and_shorts_receive_when_rate_is_positive() {
        // F = +0.0000125/hr, oracle 100, 2.0 units. payment = 2·100·0.0000125 = 0.0025.
        let long = Funding::accrue(Fx::signed(Side::Bid, 2.0), Fx::px(100.0), 1_250);
        let short = Funding::accrue(Fx::signed(Side::Ask, 2.0), Fx::px(100.0), 1_250);
        assert!((long - (-0.0025)).abs() <= 1e-12); // long pays
        assert!((short - 0.0025).abs() <= 1e-12); // short receives
        assert!((Funding::accrue(SignedQty::zero(), Fx::px(100.0), 1_250)).abs() <= 1e-12);
    }

    #[test]
    fn sign_flips_with_a_negative_rate() {
        // F < 0 ⇒ shorts pay longs: a long now receives.
        assert!(Funding::accrue(Fx::signed(Side::Bid, 1.0), Fx::px(50.0), -2_000) > 0.0);
    }
}

mod taker_fill {
    use base::{Exec, Side};

    use crate::tests::fixture::Fx;
    use crate::{FillModel, TakerFill};

    #[test]
    fn fills_the_whole_order_on_the_first_reaching_trade() {
        let mut order = TakerFill::new(Side::Bid, Fx::px(100.0), Fx::qty(3.0));
        // A tiny sell of 0.1 at our bid fills the entire 3.0 (optimistic — ignores queue/size).
        assert_eq!(order.on_trade(Side::Ask, Exec::new(Fx::px(100.0), Fx::qty(0.1))), Fx::qty(3.0));
        assert!(order.is_filled());
    }

    #[test]
    fn ignores_trades_that_do_not_reach() {
        let mut order = TakerFill::new(Side::Bid, Fx::px(100.0), Fx::qty(1.0));
        assert_eq!(order.on_trade(Side::Bid, Exec::new(Fx::px(100.0), Fx::qty(5.0))), Fx::qty(0.0)); // wrong side
        assert_eq!(order.on_trade(Side::Ask, Exec::new(Fx::px(101.0), Fx::qty(5.0))), Fx::qty(0.0)); // above bid
        assert!(!order.is_filled());
    }
}

mod latency {
    use base::MonoInstant;

    use crate::{Latency, LatencyModel};

    #[test]
    fn offsets_push_action_and_feed_times_forward() {
        let latency = Latency::new(50, 30);
        assert_eq!(latency.acts_at(MonoInstant::new(1_000)), MonoInstant::new(1_050));
        assert_eq!(latency.seen_at(MonoInstant::new(2_000)), MonoInstant::new(2_030));
    }

    #[test]
    fn zero_latency_is_the_identity() {
        let latency = Latency::zero();
        assert_eq!(latency.acts_at(MonoInstant::new(7)), MonoInstant::new(7));
        assert_eq!(latency.seen_at(MonoInstant::new(7)), MonoInstant::new(7));
    }
}

mod maker_fill {
    use base::Side;

    use crate::tests::fixture::Fx;
    use crate::{FillModel, MakerFill};

    #[test]
    fn fills_only_after_the_queue_ahead_clears() {
        // Resting bid at 100, 5.0 ahead of us, our size 3.0.
        let mut order = MakerFill::new(Side::Bid, Fx::px(100.0), Fx::qty(5.0), Fx::qty(3.0));

        // A sell of 4.0 into the bid clears 4.0 of the queue — no fill for us yet.
        assert_eq!(order.on_trade(Side::Ask, Fx::exec(100.0, 4.0)), Fx::qty(0.0));
        // Next sell of 3.0: clears the last 1.0 of queue, fills 2.0 of our 3.0.
        assert_eq!(order.on_trade(Side::Ask, Fx::exec(100.0, 3.0)), Fx::qty(2.0));
        assert_eq!(order.remaining(), Fx::qty(1.0));
        // A final sell fills the rest; surplus volume is not over-filled.
        assert_eq!(order.on_trade(Side::Ask, Fx::exec(99.5, 5.0)), Fx::qty(1.0));
        assert!(order.is_filled());
    }

    #[test]
    fn ignores_trades_that_do_not_reach_the_level() {
        let mut bid = MakerFill::new(Side::Bid, Fx::px(100.0), Fx::qty(0.0), Fx::qty(2.0));
        // Buy aggressor (wrong side for a resting bid) → no fill.
        assert_eq!(bid.on_trade(Side::Bid, Fx::exec(100.0, 5.0)), Fx::qty(0.0));
        // Sell printing above our bid never reached us → no fill.
        assert_eq!(bid.on_trade(Side::Ask, Fx::exec(101.0, 5.0)), Fx::qty(0.0));
        // Sell at our price with no queue ahead fills immediately.
        assert_eq!(bid.on_trade(Side::Ask, Fx::exec(100.0, 2.0)), Fx::qty(2.0));
        assert!(bid.is_filled());
    }

    #[test]
    fn resting_ask_fills_on_buy_aggressors_at_or_above() {
        let mut ask = MakerFill::new(Side::Ask, Fx::px(100.0), Fx::qty(0.0), Fx::qty(1.0));
        assert_eq!(ask.on_trade(Side::Bid, Fx::exec(100.5, 1.0)), Fx::qty(1.0)); // buy through → fills
        assert!(ask.is_filled());
    }
}
