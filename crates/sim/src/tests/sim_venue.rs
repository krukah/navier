use std::collections::BTreeMap;

use base::{AssetId, Cloid, Exec, Level, MonoInstant, Pxx, Qty, Side};
use venue::{MarketEvent, OrderAction, OrderPlan, PlaceOrder, Trade};

use crate::{FillKind, Latency, SimVenue};

fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

fn lvl(p: f64, s: f64) -> Level {
    Level::new(px(p), qty(s))
}

const BTC: AssetId = AssetId::new(0);

fn snapshot() -> MarketEvent {
    MarketEvent::L2Snapshot {
        asset: BTC,
        bids: vec![lvl(100.0, 5.0)],
        asks: vec![lvl(101.0, 5.0)],
        t_mono: MonoInstant::new(1),
        t_wall: base::WallMs::new(1),
    }
}

fn place(cloid: u128, side: Side, price: f64, size: f64) -> BTreeMap<AssetId, OrderPlan> {
    let mut plans = BTreeMap::new();
    plans.insert(
        BTC,
        OrderPlan {
            actions: vec![OrderAction::Place(vec![PlaceOrder {
                asset: BTC,
                side,
                exec: Exec::new(px(price), qty(size)),
                cloid: Cloid::new(cloid),
                reduce_only: false,
            }])],
        },
    );
    plans
}

fn sell(price: f64, size: f64, t: u64) -> MarketEvent {
    MarketEvent::Trade {
        trade: Trade {
            asset: BTC,
            aggressor: Side::Ask,
            exec: Exec::new(px(price), qty(size)),
        },
        t_mono: MonoInstant::new(t),
    }
}

#[test]
fn an_order_cannot_fill_the_trade_it_reacted_to_even_at_zero_latency() {
    let mut venue = SimVenue::new(FillKind::Immediate, Latency::zero());
    venue.on_event(&snapshot(), MonoInstant::new(1));
    // Place at t=10 (reacting to that tick), then a trade at the SAME t=10.
    venue.apply_plan(&place(1, Side::Bid, 100.0, 1.0), MonoInstant::new(10));
    let fills = venue.on_event(&sell(100.0, 5.0, 10), MonoInstant::new(10));
    assert!(
        fills.is_empty(),
        "order live_at=10 must not match the t=10 trade"
    );
    // A later trade does fill it.
    let fills = venue.on_event(&sell(100.0, 5.0, 11), MonoInstant::new(11));
    assert_eq!(fills.len(), 1);
}

#[test]
fn maker_fills_only_after_the_queue_ahead_clears() {
    let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
    venue.on_event(&snapshot(), MonoInstant::new(1)); // 5.0 resting at our bid price
    venue.apply_plan(&place(1, Side::Bid, 100.0, 2.0), MonoInstant::new(2));
    // 4.0 sells through: clears 4.0 of the 5.0 queue ahead — no fill yet.
    assert!(
        venue
            .on_event(&sell(100.0, 4.0, 3), MonoInstant::new(3))
            .is_empty()
    );
    // 3.0 more: clears the last 1.0, fills our 2.0.
    let fills = venue.on_event(&sell(100.0, 3.0, 4), MonoInstant::new(4));
    assert_eq!(fills.len(), 1);
    match &fills[0] {
        MarketEvent::OwnFill {
            cloid, qty, price, ..
        } => {
            assert_eq!(*cloid, Cloid::new(1));
            assert_eq!(*qty, qty_2());
            assert_eq!(*price, px(100.0)); // fills at our resting price
        }
        _ => panic!("expected an own fill"),
    }
}

fn qty_2() -> Qty {
    qty(2.0)
}

#[test]
fn inside_the_spread_there_is_no_queue_ahead() {
    let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
    venue.on_event(&snapshot(), MonoInstant::new(1)); // touch 100/101
    // Bid at 100.5 improves the touch ⇒ queue_ahead 0 ⇒ first reaching trade fills.
    venue.apply_plan(&place(1, Side::Bid, 100.5, 1.0), MonoInstant::new(2));
    let fills = venue.on_event(&sell(100.5, 0.5, 3), MonoInstant::new(3));
    assert_eq!(fills.len(), 1);
}
