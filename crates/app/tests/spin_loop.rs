//! The full spin loop through sim: the committed reference journal, replayed by
//! `sim::JournalSource` into the engine `Pipeline` driving the reference `MicroPricer`, must carry
//! book → signals → strategy → allocator → risk → OMS diff to an `OrderPlan`. Only `app` may name
//! both `sim` and `engine`. The maker is an uncalibrated placeholder; the loop is real.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use base::*;
use engine::Pipeline;
use oms::Oms;
use risk::Limits;
use strategy::{Budget, MicroPricer, MmParams};
use venue::{MarketDataSource, OrderAction};

const BTC: AssetId = AssetId::new(0);

/// Decimal literals and the committed reference journal.
struct Fixture;

impl Fixture {
    fn px(v: &str) -> Pxx {
        Pxx::from_decimal_str(v).unwrap()
    }

    fn qty(v: &str) -> Qty {
        Qty::from_decimal_str(v).unwrap()
    }

    fn usd(v: &str) -> Notional {
        Notional::of(Self::px(v), Self::qty("1"))
    }

    fn reference_journal() -> Vec<u8> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../research/fixtures/reference.journal")
            .canonicalize()
            .expect("reference fixture exists");
        fs::read(path).unwrap()
    }

    fn placed(plan: &venue::OrderPlan) -> usize {
        plan.actions()
            .iter()
            .map(|a| match a {
                OrderAction::Place(v) => v.len(),
                _ => 0,
            })
            .sum()
    }
}

#[test]
fn replayed_session_drives_the_reference_maker_to_an_order_plan() {
    let journal = Fixture::reference_journal();
    let mut source = sim::JournalSource::open(journal.as_slice()).unwrap();
    let clock = source.clock();

    // One maker rung per side, $1 off the microprice; generous risk/budget so nothing clamps.
    let (px, qty, usd) = (Fixture::px, Fixture::qty, Fixture::usd);
    let maker = MicroPricer::new(
        StrategyId::new(1),
        vec![BTC],
        MmParams::new(px("1"), px("1"), 1, qty("1"), Pxx::from_mantissa(0)),
    );
    let mut pipeline = Pipeline::new(
        vec![maker],
        Budget::new(8, usd("1000000")),
        Limits::new(500, qty("100"), usd("1000000"), qty("100")),
        Oms::new(px("0.01"), qty("0.001")),
    );

    // Replay the recorded events through the full loop, advancing the engine clock from the
    // virtual clock the source drives — exactly the live tick boundaries.
    let mut plans = BTreeMap::new();
    while let Some(event) = source.poll() {
        // The recorded mark arrives with the asset-ctx event near the end of the session, so
        // only the final tick (mark known) clears the risk price-sanity gate and quotes.
        plans = pipeline.on_events(std::slice::from_ref(&event), clock.now());
    }

    let plan = plans.get(&BTC).expect("a plan for BTC once the mark is known");
    assert_eq!(Fixture::placed(plan), 2, "a two-sided maker quote reached the OrderPlan");
    assert_eq!(pipeline.position(BTC), SignedQty::zero()); // no fills replayed → still flat
}
