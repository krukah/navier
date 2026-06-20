use base::*;
use venue::{OrderAction, OrderPlan};

use crate::Oms;

fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

fn level(price: f64, size: f64) -> TargetLevel {
    TargetLevel::new(px(price), qty(size), false)
}

fn book(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>) -> TargetBook {
    TargetBook::new(bids, asks)
}

/// A tight band: 0.01 price, 0.001 size.
fn oms() -> Oms {
    Oms::new(px(0.01), qty(0.001))
}

const BTC: AssetId = AssetId::new(0);

fn count(plan: &OrderPlan, which: fn(&OrderAction) -> Option<usize>) -> usize {
    plan.actions.iter().filter_map(which).sum()
}

fn places(a: &OrderAction) -> Option<usize> {
    matches!(a, OrderAction::Place(_)).then(|| match a {
        OrderAction::Place(v) => v.len(),
        _ => 0,
    })
}

fn modifies(a: &OrderAction) -> Option<usize> {
    matches!(a, OrderAction::BatchModify(_)).then(|| match a {
        OrderAction::BatchModify(v) => v.len(),
        _ => 0,
    })
}

fn cancels(a: &OrderAction) -> Option<usize> {
    matches!(a, OrderAction::CancelByCloid(_)).then(|| match a {
        OrderAction::CancelByCloid(v) => v.len(),
        _ => 0,
    })
}

#[test]
fn empty_believed_state_places_every_target_level() {
    let mut oms = oms();
    let plan = oms.diff(
        BTC,
        &book(
            vec![level(100.0, 1.0), level(99.0, 1.0)],
            vec![level(101.0, 1.0)],
        ),
    );
    assert_eq!(count(&plan, places), 3);
    assert_eq!(count(&plan, modifies), 0);
    assert_eq!(oms.resting_count(), 3);
}

#[test]
fn re_diffing_the_same_target_is_a_no_op() {
    let mut oms = oms();
    let target = book(vec![level(100.0, 1.0)], vec![level(101.0, 1.0)]);
    oms.diff(BTC, &target);
    let plan = oms.diff(BTC, &target);
    assert!(plan.is_empty(), "steady state must emit nothing");
}

#[test]
fn within_band_drift_is_left_untouched() {
    let mut oms = oms();
    oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![]));
    // A sub-tolerance nudge (0.005 < 0.01) → no action.
    let plan = oms.diff(BTC, &book(vec![level(100.005, 1.0)], vec![]));
    assert!(plan.is_empty());
}

#[test]
fn a_vanished_rung_cancels_while_a_new_side_places() {
    let mut oms = oms();
    oms.diff(
        BTC,
        &book(vec![level(100.0, 1.0), level(99.0, 1.0)], vec![]),
    );
    // Drop the back bid (99) and add an ask: the 99 rung cancels, the ask places, the
    // 100 bid is untouched. (A lone rung *moving* would be a batchModify, not a cancel.)
    let plan = oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![level(101.0, 1.0)]));
    assert_eq!(count(&plan, cancels), 1);
    assert_eq!(count(&plan, places), 1);
    assert_eq!(count(&plan, modifies), 0);
    assert_eq!(oms.resting_count(), 2); // 100 bid + 101 ask
    // Cancels precede places in the plan (free budget first).
    assert!(matches!(
        plan.actions.first(),
        Some(OrderAction::CancelByCloid(_))
    ));
}
