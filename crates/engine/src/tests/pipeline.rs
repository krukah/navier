use base::{Cloid, MonoInstant, Side, SignedQty};
use venue::MarketEvent;

use super::fixture::Fixture;
use super::pair_quoter::PairQuoter;
use crate::Pipeline;

const BTC: base::AssetId = PairQuoter::ASSET;

#[test]
fn full_loop_emits_a_two_sided_plan() {
    let mut pipe = Pipeline::paired();
    let plans = pipe.on_events(&[Fixture::seed(), Fixture::funding(100.25)], MonoInstant::new(3));
    let plan = plans.get(&BTC).expect("a plan for BTC");
    let placed: usize = plan
        .actions()
        .iter()
        .map(|a| match a {
            venue::OrderAction::Place(v) => v.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(placed, 2);
}

#[test]
fn without_a_mark_the_loop_does_not_quote() {
    let mut pipe = Pipeline::paired();
    let plans = pipe.on_events(&[Fixture::seed()], MonoInstant::new(3));
    assert!(plans.is_empty());
}

#[test]
fn steady_state_re_tick_is_a_no_op() {
    let mut pipe = Pipeline::paired();
    pipe.on_events(&[Fixture::seed(), Fixture::funding(100.25)], MonoInstant::new(3));
    let plans = pipe.on_events(&[], MonoInstant::new(4));
    assert!(plans.is_empty());
}

#[test]
fn an_own_fill_moves_the_inventory_view() {
    let mut pipe = Pipeline::paired();
    pipe.on_events(&[Fixture::seed(), Fixture::funding(100.25)], MonoInstant::new(3));
    pipe.on_events(
        &[MarketEvent::OwnFill {
            asset: BTC,
            cloid: Cloid::new(0),
            side: Side::Bid,
            price: Fixture::px(99.25),
            qty: Fixture::qty(1.0),
            fee: base::Notional::from_mantissa(0),
            t_mono: MonoInstant::new(5),
        }],
        MonoInstant::new(6),
    );
    assert_eq!(pipe.position(BTC), SignedQty::new(Side::Bid, Fixture::qty(1.0)));
}
