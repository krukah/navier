//! Full spin loop exercised through sim (RUNTIME §3, ARCHITECTURE).
//!
//! Wires the in-memory replay venue (`sim::JournalSource` over the committed reference
//! journal) into the engine `Pipeline` driving the **reference** `MicropriceMaker`, and
//! asserts the whole chain — book reconstruction → signal substrate → strategy → Allocator →
//! risk gate → OMS diff — turns recorded market data into an `OrderPlan`. `app` is the
//! composition root, the only crate that may name both `sim` and `engine`, so the end-to-end
//! wiring test lives here. The maker is an uncalibrated placeholder; the loop is real.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use base::*;
use engine::Pipeline;
use oms::Oms;
use risk::Limits;
use strategy::{Budget, MicropriceMaker, MmParams};
use venue::{MarketDataSource, OrderAction};

const BTC: AssetId = AssetId::new(0);

fn px(v: f64) -> Pxx {
    Pxx::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

fn usd(v: f64) -> Notional {
    Notional::of(px(v), qty(1.0))
}

fn reference_journal() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/fixtures/reference.journal")
        .canonicalize()
        .expect("reference fixture exists");
    fs::read(path).unwrap()
}

fn placed(plan: &venue::OrderPlan) -> usize {
    plan.actions
        .iter()
        .map(|a| match a {
            OrderAction::Place(v) => v.len(),
            _ => 0,
        })
        .sum()
}

#[test]
fn replayed_session_drives_the_reference_maker_to_an_order_plan() {
    let journal = reference_journal();
    let mut source = sim::JournalSource::open(journal.as_slice()).unwrap();
    let clock = source.clock();

    // One maker rung per side, $1 off the microprice; generous risk/budget so nothing clamps.
    let maker = MicropriceMaker::new(
        StrategyId::new(1),
        vec![BTC],
        MmParams::new(px(1.0), px(1.0), 1, qty(1.0), px(0.0)),
    );
    let mut pipeline = Pipeline::new(
        vec![maker],
        Budget::new(8, usd(1_000_000.0)),
        Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0)),
        Oms::new(px(0.01), qty(0.001)),
    );

    // Replay the recorded events through the full loop, advancing the engine clock from the
    // virtual clock the source drives — exactly the live tick boundaries (RESEARCH §3).
    let mut plans = BTreeMap::new();
    while let Some(event) = source.poll() {
        // The recorded mark arrives with the asset-ctx event near the end of the session, so
        // only the final tick (mark known) clears the risk price-sanity gate and quotes.
        plans = pipeline.on_events(std::slice::from_ref(&event), clock.now());
    }

    let plan = plans
        .get(&BTC)
        .expect("a plan for BTC once the mark is known");
    assert_eq!(
        placed(plan),
        2,
        "a two-sided maker quote reached the OrderPlan"
    );
    assert_eq!(pipeline.position(BTC), SignedQty::zero()); // no fills replayed → still flat
}
