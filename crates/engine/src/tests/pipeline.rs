use base::*;
use oms::Oms;
use risk::Limits;
use signal::Snapshot;
use strategy::{Budget, IntentBuf, InventoryView, Strategy};
use venue::MarketEvent;

use crate::Pipeline;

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

/// A throwaway maker that rests one bid + one ask one dollar off the microprice, to prove
/// the wiring carries intents through to an `OrderPlan`.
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
        use strategy::QuoteIntent;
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

fn pipeline() -> Pipeline<PairQuoter> {
    let budget = Budget::new(8, usd(1_000_000.0));
    let limits = Limits::new(500, qty(100.0), usd(1_000_000.0), qty(100.0));
    Pipeline::new(
        vec![PairQuoter],
        budget,
        limits,
        Oms::new(px(0.01), qty(0.001)),
    )
}

fn snapshot() -> MarketEvent {
    MarketEvent::L2Snapshot {
        asset: BTC,
        bids: vec![lvl(100.0, 3.0)],
        asks: vec![lvl(100.5, 2.0)],
        t_mono: MonoInstant::new(1),
        t_wall: WallMs::new(1),
    }
}

fn funding(mark: f64) -> MarketEvent {
    MarketEvent::FundingCtx {
        asset: BTC,
        oracle: px(mark),
        mark: px(mark),
        funding: 0,
        t_mono: MonoInstant::new(2),
    }
}

#[test]
fn full_loop_emits_a_two_sided_plan() {
    let mut pipe = pipeline();
    let plans = pipe.on_events(&[snapshot(), funding(100.25)], MonoInstant::new(3));
    let plan = plans.get(&BTC).expect("a plan for BTC");
    let placed: usize = plan
        .actions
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
    let mut pipe = pipeline();
    let plans = pipe.on_events(&[snapshot()], MonoInstant::new(3));
    assert!(plans.is_empty());
}

#[test]
fn steady_state_re_tick_is_a_no_op() {
    let mut pipe = pipeline();
    pipe.on_events(&[snapshot(), funding(100.25)], MonoInstant::new(3));
    let plans = pipe.on_events(&[], MonoInstant::new(4));
    assert!(plans.is_empty());
}

#[test]
fn an_own_fill_moves_the_inventory_view() {
    let mut pipe = pipeline();
    pipe.on_events(&[snapshot(), funding(100.25)], MonoInstant::new(3));
    pipe.on_events(
        &[MarketEvent::OwnFill {
            asset: BTC,
            cloid: Cloid::new(0),
            side: Side::Bid,
            price: px(99.25),
            qty: qty(1.0),
            fee: base::Notional::from_mantissa(0),
            t_mono: MonoInstant::new(5),
        }],
        MonoInstant::new(6),
    );
    assert_eq!(pipe.position(BTC), SignedQty::new(Side::Bid, qty(1.0)));
}
