use base::*;
use venue::OrderAction;

use crate::tests::fixture::Fixture;

#[test]
fn empty_believed_state_places_every_target_level() {
    let mut oms = Fixture::oms();
    let plan = oms.diff(
        Fixture::BTC,
        &Fixture::book(vec![Fixture::level(100.0, 1.0), Fixture::level(99.0, 1.0)], vec![Fixture::level(101.0, 1.0)]),
    );
    assert_eq!(Fixture::count(&plan, Fixture::places), 3);
    assert_eq!(Fixture::count(&plan, Fixture::modifies), 0);
    assert_eq!(oms.resting_count(), 3);
}

#[test]
fn re_diffing_the_same_target_is_a_no_op() {
    let mut oms = Fixture::oms();
    let target = Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![Fixture::level(101.0, 1.0)]);
    oms.diff(Fixture::BTC, &target);
    let plan = oms.diff(Fixture::BTC, &target);
    assert!(plan.is_empty(), "steady state must emit nothing");
}

#[test]
fn within_band_drift_is_left_untouched() {
    let mut oms = Fixture::oms();
    oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![]));
    // A sub-tolerance nudge (0.005 < 0.01) → no action.
    let plan = oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.005, 1.0)], vec![]));
    assert!(plan.is_empty());
}

#[test]
fn a_vanished_rung_cancels_while_a_new_side_places() {
    let mut oms = Fixture::oms();
    oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0), Fixture::level(99.0, 1.0)], vec![]));
    // Drop the back bid (99) and add an ask: the 99 rung cancels, the ask places, the
    // 100 bid is untouched. (A lone rung *moving* would be a batchModify, not a cancel.)
    let plan =
        oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![Fixture::level(101.0, 1.0)]));
    assert_eq!(Fixture::count(&plan, Fixture::cancels), 1);
    assert_eq!(Fixture::count(&plan, Fixture::places), 1);
    assert_eq!(Fixture::count(&plan, Fixture::modifies), 0);
    assert_eq!(oms.resting_count(), 2); // 100 bid + 101 ask
    // Cancels precede places in the plan (free budget first).
    assert!(matches!(plan.actions().first(), Some(OrderAction::CancelByCloid(_))));
}

#[test]
fn a_drift_outside_the_band_is_a_batch_modify_keeping_the_cloid() {
    let mut oms = Fixture::oms();
    oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![]));
    let cloid = oms.resting().next().unwrap().cloid();
    // Move the bid 100.0 → 99.5 (outside the 0.01 band): one modify, no place/cancel.
    let plan = oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(99.5, 1.0)], vec![]));
    assert_eq!(Fixture::count(&plan, Fixture::modifies), 1);
    assert_eq!(Fixture::count(&plan, Fixture::places) + Fixture::count(&plan, Fixture::cancels), 0);
    // The cloid is preserved (atomic replace), and there is still one resting order.
    assert!(oms.resting_order(cloid).is_some());
    assert_eq!(oms.resting_count(), 1);
}

#[test]
fn a_partial_fill_shrinks_the_believed_size_then_a_full_fill_drops_it() {
    let mut oms = Fixture::oms();
    oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![]));
    let cloid = oms.resting().next().unwrap().cloid();
    oms.on_fill(cloid, Fixture::qty(0.4)); // 0.4 of 1.0 → still resting at 0.6
    assert_eq!(oms.resting_count(), 1);
    assert_eq!(oms.resting_order(cloid).unwrap().exec().qty(), Fixture::qty(0.6));
    oms.on_fill(cloid, Fixture::qty(0.6)); // the rest fills → gone
    assert_eq!(oms.resting_count(), 0);
}

#[test]
fn a_fill_for_an_unknown_cloid_is_ignored() {
    let mut oms = Fixture::oms();
    oms.on_fill(Cloid::new(999), Fixture::qty(1.0));
    assert_eq!(oms.resting_count(), 0);
}

#[test]
fn a_rejected_order_is_dropped_then_re_placed_on_the_next_diff() {
    let mut oms = Fixture::oms();
    oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![]));
    let cloid = oms.resting().next().unwrap().cloid();
    // Re-diffing the same target is the no-churn steady state: nothing to do.
    let steady = oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![]));
    assert_eq!(steady.actions().len(), 0);
    // The venue rejected it → drop the believed order.
    oms.on_reject(cloid);
    assert_eq!(oms.resting_count(), 0);
    // Now the same target rung looks unfilled, so the next diff re-places it (fresh cloid).
    let plan = oms.diff(Fixture::BTC, &Fixture::book(vec![Fixture::level(100.0, 1.0)], vec![]));
    assert_eq!(Fixture::count(&plan, Fixture::places), 1);
    assert_eq!(oms.resting_count(), 1);
    assert!(oms.resting_order(cloid).is_none()); // a fresh cloid, not the rejected one
}

#[test]
fn a_reject_for_an_unknown_cloid_is_ignored() {
    let mut oms = Fixture::oms();
    oms.on_reject(Cloid::new(999));
    assert_eq!(oms.resting_count(), 0);
}
