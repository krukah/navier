//! Full spin loop exercised through sim (RUNTIME §3, ARCHITECTURE).
//!
//! Wires the in-memory replay venue (`sim::JournalSource` over the committed reference
//! journal) into the engine `Pipeline` and asserts the whole chain — book reconstruction →
//! signal substrate → strategy → Allocator → risk gate → OMS diff — turns recorded market
//! data into an `OrderPlan`. `app` is the composition root, the only crate that may name both
//! `sim` and `engine`, so the end-to-end wiring test lives here.

use std::fs;
use std::path::PathBuf;

use base::*;
use engine::Pipeline;
use oms::Oms;
use risk::Limits;
use signal::FeatureSnapshot;
use strategy::{Budget, IntentBuf, InventoryView, QuoteIntent, Strategy};
use venue::{MarketDataSource, OrderAction};

const BTC: AssetId = AssetId::new(0);

fn px(v: f64) -> Price {
    Price::from_mantissa((v * 1e8) as i64)
}

fn qty(v: f64) -> Qty {
    Qty::from_mantissa((v * 1e8) as i64)
}

fn usd(v: f64) -> Notional {
    Notional::of(px(v), qty(1.0))
}

/// A throwaway maker resting one bid + one ask a dollar off the microprice — enough to drive
/// the loop end-to-end. The calibrated reference MM is its own task.
struct MicropriceQuoter;

impl Strategy for MicropriceQuoter {
    type Params = ();

    fn id(&self) -> StrategyId {
        StrategyId::new(1)
    }

    fn enabled(&self, _: AssetId) -> bool {
        true
    }

    fn on_features(
        &mut self,
        snap: &FeatureSnapshot<'_>,
        _: &InventoryView<'_>,
        out: &mut IntentBuf,
    ) {
        if let Some(micro) = snap.microprice(BTC) {
            let anchor = (micro * 1e8) as i64;
            let bid = Price::from_mantissa(anchor - 100_000_000);
            let ask = Price::from_mantissa(anchor + 100_000_000);
            out.push(QuoteIntent::new(
                self.id(),
                BTC,
                Side::Bid,
                Exec::new(bid, qty(1.0)),
            ));
            out.push(QuoteIntent::new(
                self.id(),
                BTC,
                Side::Ask,
                Exec::new(ask, qty(1.0)),
            ));
        }
    }

    fn target_inventory(&self, _: &FeatureSnapshot<'_>, _: AssetId) -> SignedQty {
        SignedQty::zero()
    }

    fn reload(&mut self, _: ()) {}
}

fn reference_journal() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/fixtures/reference.journal")
        .canonicalize()
        .expect("reference fixture exists");
    fs::read(path).unwrap()
}

#[test]
fn replayed_session_drives_the_pipeline_to_an_order_plan() {
    let journal = reference_journal();
    let mut source = sim::JournalSource::open(journal.as_slice()).unwrap();
    let clock = source.clock();

    let mut pipeline = Pipeline::new(
        vec![MicropriceQuoter],
        Budget::new(8, usd(1_000_000.0)),
        Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0)),
        Oms::new(px(0.01), qty(0.001)),
    );

    // Replay the recorded events through the full loop, advancing the engine clock from the
    // virtual clock the source drives — exactly the live tick boundaries (RESEARCH §3).
    let mut plans = std::collections::BTreeMap::new();
    while let Some(event) = source.poll() {
        // The recorded mark arrives with the asset-ctx event near the end of the session, so
        // only the final tick (mark known) produces quotes.
        plans = pipeline.on_events(std::slice::from_ref(&event), clock.now_mono());
    }

    // After the asset-ctx event supplied a mark, the quoter's bid+ask compose, pass risk, and
    // diff into placements from the empty believed book.
    let plan = plans
        .get(&BTC)
        .expect("a plan for BTC once the mark is known");
    let placed: usize = plan
        .actions
        .iter()
        .map(|a| match a {
            OrderAction::Place(v) => v.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(placed, 2, "a two-sided maker quote reached the OrderPlan");
    assert_eq!(pipeline.position(BTC), SignedQty::zero()); // no fills replayed → still flat
}
