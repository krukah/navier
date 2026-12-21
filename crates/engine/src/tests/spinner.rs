use base::{ManualClock, Side, SignedQty};
use venue::EngineFeedback;

use super::fixture::Fixture;
use super::pair_quoter::PairQuoter;
use crate::{EgressTx, FeedbackTx, IngressTx, Spinner};

const BTC: base::AssetId = PairQuoter::ASSET;

#[test]
fn a_tick_drains_ingress_folds_the_pipeline_and_pushes_a_plan_to_egress() {
    let mut spinner = Spinner::<PairQuoter, ManualClock>::paired();
    let (mut itx, mut irx) = IngressTx::ring(8);
    let (mut etx, mut erx) = EgressTx::ring(8);
    let (_ftx, mut frx) = FeedbackTx::ring(8);
    itx.push(Fixture::seed()).unwrap();
    itx.push(Fixture::funding(100.25)).unwrap();
    let pushed = spinner.tick(&mut irx, &mut frx, &mut etx);
    assert_eq!(pushed, 1, "one instrument's plan");
    assert!(erx.next().is_some(), "a plan landed on the egress ring");
    assert!(irx.next().is_none(), "ingress fully drained");
}

#[test]
fn an_empty_tick_pushes_nothing() {
    let mut spinner = Spinner::<PairQuoter, ManualClock>::paired();
    let (_itx, mut irx) = IngressTx::ring(4);
    let (mut etx, mut erx) = EgressTx::ring(4);
    let (_ftx, mut frx) = FeedbackTx::ring(4);
    assert_eq!(spinner.tick(&mut irx, &mut frx, &mut etx), 0);
    assert!(erx.next().is_none());
}

#[test]
fn a_tick_routes_set_inventory_feedback_into_believed_position() {
    let mut spinner = Spinner::<PairQuoter, ManualClock>::paired();
    let (_itx, mut irx) = IngressTx::ring(4);
    let (mut etx, _erx) = EgressTx::ring(4);
    let (mut ftx, mut frx) = FeedbackTx::ring(4);
    assert_eq!(spinner.position(BTC), SignedQty::zero(), "starts flat");
    let held = SignedQty::new(Side::Ask, Fixture::qty(0.7));
    ftx.push(EngineFeedback::Assign(BTC, held)).unwrap();
    spinner.tick(&mut irx, &mut frx, &mut etx);
    assert_eq!(spinner.position(BTC), held, "poll overwrote believed inventory");
}
