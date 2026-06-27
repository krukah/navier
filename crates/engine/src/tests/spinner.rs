use base::*;
use oms::Oms;
use risk::Limits;
use signal::Snapshot;
use strategy::{Budget, IntentBuf, InventoryView, QuoteIntent, Strategy};
use venue::{EngineFeedback, MarketEvent};

use crate::{Pipeline, Spinner, egress, feedback, ingress};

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

fn lvl(price: f64, size: f64) -> Level {
    Level::new(px(price), qty(size))
}

/// A throwaway maker resting one bid + one ask around the microprice (mirrors the pipeline test).
struct PairQuoter;

impl Strategy for PairQuoter {
    type Params = ();

    fn id(&self) -> StrategyId {
        StrategyId::new(1)
    }

    fn enabled(&self, _: AssetId) -> bool {
        true
    }

    fn on_features(&mut self, snap: &Snapshot<'_>, _: &InventoryView<'_>, out: &mut IntentBuf) {
        if let Some(micro) = snap.microprice(BTC) {
            let bid = Pxx::from_mantissa((micro * 1e8) as i64 - 100_000_000);
            let ask = Pxx::from_mantissa((micro * 1e8) as i64 + 100_000_000);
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

    fn target_inventory(&self, _: &Snapshot<'_>, _: AssetId) -> SignedQty {
        SignedQty::zero()
    }

    fn reload(&mut self, _: ()) {}
}

fn spinner() -> Spinner<PairQuoter, ManualClock> {
    let pipeline = Pipeline::new(
        vec![PairQuoter],
        Budget::new(8, usd(1_000_000.0)),
        Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0)),
        Oms::new(px(0.01), qty(0.001)),
    );
    Spinner::new(pipeline, ManualClock::new(0))
}

#[test]
fn a_tick_drains_ingress_folds_the_pipeline_and_pushes_a_plan_to_egress() {
    let mut spinner = spinner();
    let (mut itx, mut irx) = ingress(8);
    let (mut etx, mut erx) = egress(8);
    let (_ftx, mut frx) = feedback(8);
    itx.push(MarketEvent::L2Snapshot {
        asset: BTC,
        bids: vec![lvl(100.0, 3.0)],
        asks: vec![lvl(100.5, 2.0)],
        t_mono: MonoInstant::new(1),
        t_wall: WallMs::new(1),
    })
    .unwrap();
    itx.push(MarketEvent::FundingCtx {
        asset: BTC,
        oracle: px(100.25),
        mark: px(100.25),
        funding: 0,
        t_mono: MonoInstant::new(2),
    })
    .unwrap();
    let pushed = spinner.tick(&mut irx, &mut frx, &mut etx);
    assert_eq!(pushed, 1, "one instrument's plan");
    assert!(erx.next().is_some(), "a plan landed on the egress ring");
    assert!(irx.next().is_none(), "ingress fully drained");
}

#[test]
fn an_empty_tick_pushes_nothing() {
    let mut spinner = spinner();
    let (_itx, mut irx) = ingress(4);
    let (mut etx, mut erx) = egress(4);
    let (_ftx, mut frx) = feedback(4);
    assert_eq!(spinner.tick(&mut irx, &mut frx, &mut etx), 0);
    assert!(erx.next().is_none());
}

#[test]
fn a_tick_routes_set_inventory_feedback_into_believed_position() {
    let mut spinner = spinner();
    let (_itx, mut irx) = ingress(4);
    let (mut etx, _erx) = egress(4);
    let (mut ftx, mut frx) = feedback(4);
    assert_eq!(spinner.position(BTC), SignedQty::zero(), "starts flat");
    let held = SignedQty::new(Side::Ask, qty(0.7));
    ftx.push(EngineFeedback::Assign(BTC, held)).unwrap();
    spinner.tick(&mut irx, &mut frx, &mut etx);
    assert_eq!(
        spinner.position(BTC),
        held,
        "poll overwrote believed inventory"
    );
}
