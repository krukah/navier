//! The full engine spin loop: `book → signal → strategy → allocator → risk → oms → plan`.

use std::collections::BTreeMap;

use base::*;
use book::Book;
use oms::Oms;
use risk::{Limits, RiskGate};
use signal::{Fair, FeatureSnapshot};
use strategy::{Allocator, Budget, IntentBuf, Inventory, InventoryView, Strategy};
use venue::{MarketEvent, OrderPlan};

use crate::asset_state::AssetState;

/// The full decision pipeline (RUNTIME §3): folds a batch of [`MarketEvent`]s through book
/// reconstruction, the signal substrate, the enabled strategies, the Allocator, the risk
/// gate, and the OMS diff, emitting one minimal [`OrderPlan`] per instrument that changed.
///
/// Generic over a single [`Strategy`] type `S` (a homogeneous fleet) — heterogeneous
/// multi-strategy composition (MM + CARRY + PREDICTION) needs dynamic dispatch and lands when
/// those families do. Allocates per-tick scratch for now; the pinned busy-spin thread, the
/// egress ring, and steady-state buffer reuse are later runtime work. The `signal` stage
/// currently exposes only the closed-form [`Fair`] view (microprice anchor); the OFI/CVD/
/// funding accumulators join the snapshot as it grows.
pub struct Pipeline<S> {
    assets: BTreeMap<AssetId, AssetState>,
    strategies: Vec<S>,
    oms: Oms,
    budget: Budget,
    limits: Limits,
    intents: IntentBuf,
}

impl<S> Pipeline<S>
where
    S: Strategy,
{
    /// Wire the pipeline from its strategies, the per-instrument composition [`Budget`], the
    /// risk [`Limits`], and the [`Oms`]. The Allocator and risk gate are stateless.
    pub fn new(strategies: Vec<S>, budget: Budget, limits: Limits, oms: Oms) -> Self {
        Self {
            assets: BTreeMap::new(),
            strategies,
            oms,
            budget,
            limits,
            intents: IntentBuf::new(),
        }
    }

    /// Believed inventory position for `asset` (zero if unseen) — exposed for inspection.
    pub fn position(&self, asset: AssetId) -> SignedQty {
        self.assets
            .get(&asset)
            .map_or(SignedQty::zero(), |s| s.inventory.position())
    }

    /// Run one engine iteration over `events` at engine time `now`: stages 1–8 of RUNTIME §3.
    /// Returns the per-instrument `OrderPlan`s (empty plans omitted — the no-churn steady state).
    pub fn on_events(
        &mut self,
        events: &[MarketEvent],
        now: MonoInstant,
    ) -> BTreeMap<AssetId, OrderPlan> {
        for event in events {
            self.apply(event);
        }
        let (fair, inventory) = self.substrate();
        let snapshot = FeatureSnapshot::new(&fair, now);
        let view = InventoryView::new(&inventory);
        self.intents.clear();
        for strategy in self.strategies.iter_mut() {
            strategy.on_features(&snapshot, &view, &mut self.intents);
        }
        let targets = Allocator.compose(&self.intents, &self.budget);
        self.plans(targets)
    }

    /// Stages 1–4: apply one event to the affected instrument's book, mark, or inventory.
    fn apply(&mut self, event: &MarketEvent) {
        match event {
            MarketEvent::L2Snapshot {
                asset, bids, asks, ..
            } => {
                self.state(*asset).book.apply_snapshot(bids, asks);
            }
            MarketEvent::Bbo {
                asset, bid, ask, ..
            } => {
                self.state(*asset).book.apply_bbo(*bid, *ask);
            }
            MarketEvent::FundingCtx { asset, mark, .. } => {
                self.state(*asset).mark = Some(*mark);
            }
            MarketEvent::OwnFill {
                asset, side, qty, ..
            } => {
                self.state(*asset).apply_fill(*side, *qty);
            }
            // Trades feed CVD/OFI once the snapshot carries them; order-updates feed
            // reconciliation — neither moves the Fair-only snapshot or inventory yet.
            MarketEvent::Trade { .. } | MarketEvent::OwnOrderUpdate { .. } => {}
        }
    }

    /// Stage 3: materialize the per-instrument `Fair` and `Inventory` buffers the snapshot and
    /// inventory view borrow, indexed by `AssetId` (gaps are degraded/flat).
    fn substrate(&self) -> (Vec<Fair>, Vec<Inventory>) {
        let len = self
            .assets
            .keys()
            .map(|a| a.index() as usize + 1)
            .max()
            .unwrap_or(0);
        let mut fair = vec![Fair::from_book(&Book::new()); len];
        let mut inventory = vec![Inventory::flat(); len];
        for (asset, state) in &self.assets {
            let i = asset.index() as usize;
            fair[i] = Fair::from_book(&state.book);
            inventory[i] = state.inventory;
        }
        (fair, inventory)
    }

    /// Stages 7–8: gate each managed instrument's composed target (empty if it drew no
    /// intents — so vanished levels cancel) and diff it into a plan. Quoting is gated on a
    /// known mark, the risk price-sanity reference (RISK §2.1); cancels still flow.
    fn plans(&mut self, targets: BTreeMap<AssetId, TargetBook>) -> BTreeMap<AssetId, OrderPlan> {
        let mut approved: Vec<(AssetId, TargetBook)> = Vec::new();
        for asset in self.assets.keys().copied() {
            let mut target = targets.get(&asset).cloned().unwrap_or_default();
            let state = &self.assets[&asset];
            match state.mark {
                Some(mark) => {
                    RiskGate.admit(&mut target, state.inventory.position(), mark, &self.limits);
                }
                None if !target.is_empty() => continue, // no mark → do not quote (risk needs it)
                None => {}
            }
            approved.push((asset, target));
        }
        approved
            .into_iter()
            .filter_map(|(asset, target)| {
                let plan = self.oms.diff(asset, &target);
                (!plan.is_empty()).then_some((asset, plan))
            })
            .collect()
    }

    fn state(&mut self, asset: AssetId) -> &mut AssetState {
        self.assets.entry(asset).or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn lvl(price: f64, size: f64) -> Level {
        Level::new(px(price), qty(size))
    }

    /// A throwaway maker that rests one bid + one ask one tick off the microprice, to prove
    /// the wiring carries intents through to an `OrderPlan`. The real reference MM is next.
    struct PairQuoter;

    impl Strategy for PairQuoter {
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
            use strategy::QuoteIntent;
            if let Some(micro) = snap.microprice(BTC) {
                let bid = Price::from_mantissa((micro * 1e8) as i64 - 100_000_000);
                let ask = Price::from_mantissa((micro * 1e8) as i64 + 100_000_000);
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
            t_mono: MonoInstant(1),
            t_wall: WallMs(1),
        }
    }

    fn funding(mark: f64) -> MarketEvent {
        MarketEvent::FundingCtx {
            asset: BTC,
            oracle: px(mark),
            mark: px(mark),
            funding: 0,
            t_mono: MonoInstant(2),
        }
    }

    #[test]
    fn full_loop_emits_a_two_sided_plan() {
        let mut pipe = pipeline();
        let plans = pipe.on_events(&[snapshot(), funding(100.25)], MonoInstant(3));
        let plan = plans.get(&BTC).expect("a plan for BTC");
        // First tick from empty believed state → both quotes are places.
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
        // Snapshot but no funding ⇒ no mark ⇒ risk cannot run its price-sanity band ⇒ no plan.
        let plans = pipe.on_events(&[snapshot()], MonoInstant(3));
        assert!(plans.is_empty());
    }

    #[test]
    fn steady_state_re_tick_is_a_no_op() {
        let mut pipe = pipeline();
        pipe.on_events(&[snapshot(), funding(100.25)], MonoInstant(3));
        // Same book/mark next tick ⇒ OMS sees its own resting orders ⇒ nothing to do.
        let plans = pipe.on_events(&[], MonoInstant(4));
        assert!(plans.is_empty());
    }

    #[test]
    fn an_own_fill_moves_the_inventory_view() {
        let mut pipe = pipeline();
        pipe.on_events(&[snapshot(), funding(100.25)], MonoInstant(3));
        pipe.on_events(
            &[MarketEvent::OwnFill {
                asset: BTC,
                cloid: Cloid::new(0),
                side: Side::Bid,
                price: px(99.25),
                qty: qty(1.0),
                t_mono: MonoInstant(5),
            }],
            MonoInstant(6),
        );
        assert_eq!(pipe.position(BTC), SignedQty::new(Side::Bid, qty(1.0)));
    }
}
