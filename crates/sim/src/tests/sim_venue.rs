use base::{Cloid, MonoInstant, Side};
use venue::MarketEvent;

use crate::tests::fixture::Fx;
use crate::{FillKind, Latency, SimVenue};

#[test]
fn an_order_cannot_fill_the_trade_it_reacted_to_even_at_zero_latency() {
    let mut venue = SimVenue::new(FillKind::Taker, Latency::zero());
    venue.on_event(&Fx::snapshot(), MonoInstant::new(1));
    // Place at t=10 (reacting to that tick), then a trade at the SAME t=10.
    venue.apply_plan(&Fx::place(1, Side::Bid, 100.0, 1.0), MonoInstant::new(10));
    let fills = venue.on_event(&Fx::sell(100.0, 5.0, 10), MonoInstant::new(10));
    assert!(fills.is_empty(), "order live_at=10 must not match the t=10 trade");
    // A later trade does fill it.
    let fills = venue.on_event(&Fx::sell(100.0, 5.0, 11), MonoInstant::new(11));
    assert_eq!(fills.len(), 1);
}

#[test]
fn maker_fills_only_after_the_queue_ahead_clears() {
    let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
    venue.on_event(&Fx::snapshot(), MonoInstant::new(1)); // 5.0 resting at our bid price
    venue.apply_plan(&Fx::place(1, Side::Bid, 100.0, 2.0), MonoInstant::new(2));
    // 4.0 sells through: clears 4.0 of the 5.0 queue ahead — no fill yet.
    assert!(venue.on_event(&Fx::sell(100.0, 4.0, 3), MonoInstant::new(3)).is_empty());
    // 3.0 more: clears the last 1.0, fills our 2.0.
    let fills = venue.on_event(&Fx::sell(100.0, 3.0, 4), MonoInstant::new(4));
    assert_eq!(fills.len(), 1);
    match &fills[0] {
        MarketEvent::OwnFill { cloid, qty, price, .. } => {
            assert_eq!(*cloid, Cloid::new(1));
            assert_eq!(*qty, Fx::qty(2.0));
            assert_eq!(*price, Fx::px(100.0)); // fills at our resting price
        }
        _ => panic!("expected an own fill"),
    }
}

#[test]
fn inside_the_spread_there_is_no_queue_ahead() {
    let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
    venue.on_event(&Fx::snapshot(), MonoInstant::new(1)); // touch 100/101
    // Bid at 100.5 improves the touch ⇒ queue_ahead 0 ⇒ first reaching trade fills.
    venue.apply_plan(&Fx::place(1, Side::Bid, 100.5, 1.0), MonoInstant::new(2));
    let fills = venue.on_event(&Fx::sell(100.5, 0.5, 3), MonoInstant::new(3));
    assert_eq!(fills.len(), 1);
}

#[test]
fn batch_modify_reuses_the_cloid_and_cancel_removes() {
    let mut venue = SimVenue::new(FillKind::Taker, Latency::zero());
    venue.on_event(&Fx::snapshot(), MonoInstant::new(1));
    venue.apply_plan(&Fx::place(1, Side::Bid, 99.0, 1.0), MonoInstant::new(2));
    // BatchModify cloid 1 to a new price 100.0.
    venue.apply_plan(&Fx::modify(1, Side::Bid, 100.0, 1.0), MonoInstant::new(3));
    assert_eq!(venue.open_orders(), 1, "modify reuses the cloid, not a new order");
    // A trade at the new price fills it.
    assert_eq!(venue.on_event(&Fx::sell(100.0, 1.0, 4), MonoInstant::new(4)).len(), 1);
    // After it filled and was dropped, a cancel of a gone cloid is harmless.
    venue.apply_plan(&Fx::cancel(1), MonoInstant::new(5));
    assert_eq!(venue.open_orders(), 0);
}
