mod fees {
    use base::{Exec, Pxx, Qty};

    use crate::{FeeModel, Fees};

    fn exc(p: f64, s: f64) -> Exec {
        Exec::new(
            Pxx::from_mantissa((p * 1e8) as i64),
            Qty::from_mantissa((s * 1e8) as i64),
        )
    }

    #[test]
    fn maker_rebate_is_negative_taker_fee_is_positive() {
        // 2.0 bps maker rebate, 3.5 bps taker fee, on a $200 fill.
        let fees = Fees::new(-0.0002, 0.00035);
        assert!((fees.maker_fee(exc(100.0, 2.0)) - (-0.04)).abs() <= 1e-9); // 200 · −0.0002
        assert!((fees.taker_fee(exc(100.0, 2.0)) - 0.07).abs() <= 1e-9); // 200 · 0.00035
    }
}

mod funding {
    use base::{Pxx, Qty, Side, SignedQty};

    use crate::Funding;

    fn oracle(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn pos(side: Side, v: f64) -> SignedQty {
        SignedQty::new(side, Qty::from_mantissa((v * 1e8) as i64))
    }

    #[test]
    fn longs_pay_and_shorts_receive_when_rate_is_positive() {
        // F = +0.0000125/hr, oracle 100, 2.0 units. payment = 2·100·0.0000125 = 0.0025.
        let long = Funding::accrue(pos(Side::Bid, 2.0), oracle(100.0), 1_250);
        let short = Funding::accrue(pos(Side::Ask, 2.0), oracle(100.0), 1_250);
        assert!((long - (-0.0025)).abs() <= 1e-12); // long pays
        assert!((short - 0.0025).abs() <= 1e-12); // short receives
        assert!((Funding::accrue(SignedQty::zero(), oracle(100.0), 1_250)).abs() <= 1e-12);
    }

    #[test]
    fn sign_flips_with_a_negative_rate() {
        // F < 0 ⇒ shorts pay longs: a long now receives.
        assert!(Funding::accrue(pos(Side::Bid, 1.0), oracle(50.0), -2_000) > 0.0);
    }
}

mod immediate_fill {
    use base::{Exec, Pxx, Qty, Side};

    use crate::{FillModel, ImmediateFill};

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    #[test]
    fn fills_the_whole_order_on_the_first_reaching_trade() {
        let mut order = ImmediateFill::new(Side::Bid, px(100.0), qty(3.0));
        // A tiny sell of 0.1 at our bid fills the entire 3.0 (optimistic — ignores queue/size).
        assert_eq!(
            order.on_trade(Side::Ask, Exec::new(px(100.0), qty(0.1))),
            qty(3.0)
        );
        assert!(order.is_filled());
    }

    #[test]
    fn ignores_trades_that_do_not_reach() {
        let mut order = ImmediateFill::new(Side::Bid, px(100.0), qty(1.0));
        assert_eq!(
            order.on_trade(Side::Bid, Exec::new(px(100.0), qty(5.0))),
            qty(0.0)
        ); // wrong side
        assert_eq!(
            order.on_trade(Side::Ask, Exec::new(px(101.0), qty(5.0))),
            qty(0.0)
        ); // above bid
        assert!(!order.is_filled());
    }
}

mod latency {
    use base::MonoInstant;

    use crate::{Latency, LatencyModel};

    #[test]
    fn offsets_push_action_and_feed_times_forward() {
        let latency = Latency::new(50, 30);
        assert_eq!(
            latency.acts_at(MonoInstant::new(1_000)),
            MonoInstant::new(1_050)
        );
        assert_eq!(
            latency.seen_at(MonoInstant::new(2_000)),
            MonoInstant::new(2_030)
        );
    }

    #[test]
    fn zero_latency_is_the_identity() {
        let latency = Latency::zero();
        assert_eq!(latency.acts_at(MonoInstant::new(7)), MonoInstant::new(7));
        assert_eq!(latency.seen_at(MonoInstant::new(7)), MonoInstant::new(7));
    }
}

mod maker_fill {
    use base::{Exec, Pxx, Qty, Side};

    use crate::{FillModel, MakerFill};

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn exc(p: f64, s: f64) -> Exec {
        Exec::new(px(p), qty(s))
    }

    #[test]
    fn fills_only_after_the_queue_ahead_clears() {
        // Resting bid at 100, 5.0 ahead of us, our size 3.0.
        let mut order = MakerFill::new(Side::Bid, px(100.0), qty(5.0), qty(3.0));

        // A sell of 4.0 into the bid clears 4.0 of the queue — no fill for us yet.
        assert_eq!(order.on_trade(Side::Ask, exc(100.0, 4.0)), qty(0.0));
        // Next sell of 3.0: clears the last 1.0 of queue, fills 2.0 of our 3.0.
        assert_eq!(order.on_trade(Side::Ask, exc(100.0, 3.0)), qty(2.0));
        assert_eq!(order.remaining(), qty(1.0));
        // A final sell fills the rest; surplus volume is not over-filled.
        assert_eq!(order.on_trade(Side::Ask, exc(99.5, 5.0)), qty(1.0));
        assert!(order.is_filled());
    }

    #[test]
    fn ignores_trades_that_do_not_reach_the_level() {
        let mut bid = MakerFill::new(Side::Bid, px(100.0), qty(0.0), qty(2.0));
        // Buy aggressor (wrong side for a resting bid) → no fill.
        assert_eq!(bid.on_trade(Side::Bid, exc(100.0, 5.0)), qty(0.0));
        // Sell printing above our bid never reached us → no fill.
        assert_eq!(bid.on_trade(Side::Ask, exc(101.0, 5.0)), qty(0.0));
        // Sell at our price with no queue ahead fills immediately.
        assert_eq!(bid.on_trade(Side::Ask, exc(100.0, 2.0)), qty(2.0));
        assert!(bid.is_filled());
    }

    #[test]
    fn resting_ask_fills_on_buy_aggressors_at_or_above() {
        let mut ask = MakerFill::new(Side::Ask, px(100.0), qty(0.0), qty(1.0));
        assert_eq!(ask.on_trade(Side::Bid, exc(100.5, 1.0)), qty(1.0)); // buy through → fills
        assert!(ask.is_filled());
    }
}
