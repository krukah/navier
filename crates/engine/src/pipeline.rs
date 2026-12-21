//! The full engine spin loop: `book → signal → strategy → allocator → risk → oms → plan`.

use std::collections::BTreeMap;

use base::*;
use oms::Oms;
use risk::{Limits, RiskGate};
use signal::{
    CDF, EwmaVol, ExpDecay, Features, Funding, LevelWeights, Normal, Snapshot, Substrate, SubstrateConfig, VolEstimator,
};
use strategy::{Allocator, Budget, IntentBuf, Inventory, InventoryView, Portfolio, Strategy};
use venue::{MarketEvent, OrderPlan};

/// The full decision pipeline: folds a batch of [`MarketEvent`]s through the shared signal
/// [`Substrate`] (the same code `sim` replays), the strategies, the Allocator, the risk gate,
/// and the OMS diff, emitting one minimal [`OrderPlan`] per changed instrument. Generic over
/// each seam: a homogeneous [`Strategy`] fleet `S`, the [`Allocator`] `A`, and the substrate's
/// policy families `W`/`C`/`E`, all defaulted. Per-tick scratch is still allocated.
pub struct Pipeline<S, A = Portfolio, W = ExpDecay, C = Normal, E = EwmaVol> {
    substrate: Substrate<W, C, E>,
    inventories: BTreeMap<AssetId, Inventory>,
    strategies: Vec<S>,
    allocator: A,
    risk: RiskGate,
    oms: Oms,
    budget: Budget,
    limits: Limits,
    intents: IntentBuf,
}

impl<S, A, W, C, E> Pipeline<S, A, W, C, E> {
    const fn allocator(&self) -> &A {
        &self.allocator
    }

    const fn budget(&self) -> Budget {
        self.budget
    }

    const fn intents(&self) -> &IntentBuf {
        &self.intents
    }

    fn intents_mut(&mut self) -> &mut IntentBuf {
        &mut self.intents
    }

    const fn inventories(&self) -> &BTreeMap<AssetId, Inventory> {
        &self.inventories
    }

    fn inventories_mut(&mut self) -> &mut BTreeMap<AssetId, Inventory> {
        &mut self.inventories
    }

    const fn limits(&self) -> Limits {
        self.limits
    }

    fn oms_mut(&mut self) -> &mut Oms {
        &mut self.oms
    }

    const fn risk(&self) -> &RiskGate {
        &self.risk
    }

    const fn substrate(&self) -> &Substrate<W, C, E> {
        &self.substrate
    }

    fn substrate_mut(&mut self) -> &mut Substrate<W, C, E> {
        &mut self.substrate
    }
}

impl<S> Pipeline<S, Portfolio, ExpDecay, Normal, EwmaVol>
where
    S: Strategy,
{
    /// Wire the pipeline from its strategies, the per-instrument composition [`Budget`], the
    /// risk [`Limits`], and the [`Oms`], with the default [`Portfolio`] allocator and the
    /// default signal config + policy families (the dev priors).
    pub fn new(strategies: Vec<S>, budget: Budget, limits: Limits, oms: Oms) -> Self {
        Self::with_config(strategies, budget, limits, oms, SubstrateConfig::default())
    }

    /// As [`Pipeline::new`], but with an explicit signal [`SubstrateConfig`] — e.g. one loaded
    /// from the calibration artifact (`config/calibration.toml`) instead of the dev priors.
    pub fn with_config(strategies: Vec<S>, budget: Budget, limits: Limits, oms: Oms, config: SubstrateConfig) -> Self {
        Self::with_components(strategies, budget, limits, oms, Portfolio::default(), Substrate::new(config))
    }
}

impl<S, A, W, C, E> Pipeline<S, A, W, C, E>
where
    S: Strategy,
    A: Allocator,
    C: Clone + CDF,
    W: Clone + LevelWeights,
    E: Clone + VolEstimator,
{
    /// As [`Pipeline::with_config`], but over explicit seams — the [`Allocator`] `A` and a
    /// pre-built signal [`Substrate`] (its depth-weight / σ-estimator / VPIN-distribution
    /// families). Both stay swappable behind their seams; [`Portfolio`] + the
    /// default families are the canonical impls [`Pipeline::new`] picks.
    pub fn with_components(
        strategies: Vec<S>,
        budget: Budget,
        limits: Limits,
        oms: Oms,
        allocator: A,
        substrate: Substrate<W, C, E>,
    ) -> Self {
        Self {
            substrate,
            inventories: BTreeMap::new(),
            strategies,
            allocator,
            risk: RiskGate::default(),
            oms,
            budget,
            limits,
            intents: IntentBuf::new(),
        }
    }

    /// Believed inventory position for `asset` (zero if unseen) — exposed for inspection.
    pub fn position(&self, asset: AssetId) -> SignedQty {
        self.inventories()
            .get(&asset)
            .map_or(SignedQty::zero(), strategy::Inventory::position)
    }

    /// Run one engine iteration over `events` at engine time `now`: every pipeline stage.
    /// Returns the per-instrument `OrderPlan`s (empty plans omitted — the no-churn steady state).
    pub fn on_events(&mut self, events: &[MarketEvent], now: MonoInstant) -> BTreeMap<AssetId, OrderPlan> {
        for event in events {
            self.apply(event);
        }
        let (fair, features) = self.substrate_mut().materialize(now);
        let inventory = self.inventory_buffer(features.len());
        let snapshot = Snapshot::new(&fair, now).with_features(&features);
        let view = InventoryView::new(&inventory);
        self.intents_mut().clear();
        let Self {
            strategies, intents, ..
        } = self;
        for strategy in strategies {
            strategy.on_features(&snapshot, &view, intents);
        }
        let targets = self.allocator().compose(self.intents(), &self.budget());
        self.plans(&targets, &features)
    }

    /// Reconcile a venue rejection into the OMS (looped back from the post-response via the feedback
    /// ring): drop the optimistically-believed order so the next fold re-places its target rung
    ///. The spinner drains these before folding the event batch.
    pub fn on_reject(&mut self, cloid: Cloid) {
        self.oms_mut().on_reject(cloid);
    }

    /// Overwrite the believed inventory for `asset` with the authoritative `position` from the
    /// control plane's `clearinghouseState` poll (looped in via the feedback ring). This is the
    /// source of truth — it seeds inventory at startup and corrects any drift the low-latency
    /// fill-fold accrued across a reconnect. `basis` is preserved
    /// (not needed for linear skew); the per-fill fold keeps running between polls.
    pub fn set_inventory(&mut self, asset: AssetId, position: SignedQty) {
        let entry = self.inventories_mut().entry(asset).or_default();
        *entry = Inventory::new(position, entry.basis());
    }

    /// Stages 1–4: route one event into the substrate's accumulators or the inventory view.
    fn apply(&mut self, event: &MarketEvent) {
        match event {
            MarketEvent::L2Snapshot {
                asset,
                bids,
                asks,
                t_mono,
                ..
            } => {
                self.substrate_mut().apply_snapshot(*asset, bids, asks, *t_mono);
            }
            MarketEvent::Bbo {
                asset,
                bid,
                ask,
                t_mono,
            } => {
                self.substrate_mut().apply_bbo(*asset, *bid, *ask, *t_mono);
            }
            MarketEvent::Trade { trade, t_mono } => {
                self.substrate_mut()
                    .apply_trade(trade.asset(), trade.aggressor(), trade.exec(), *t_mono);
            }
            MarketEvent::FundingCtx {
                asset,
                oracle,
                mark,
                funding,
                ..
            } => {
                self.substrate_mut().apply_funding(*asset, *oracle, *mark, *funding);
            }
            MarketEvent::OwnFill {
                asset,
                cloid,
                side,
                qty,
                ..
            } => {
                self.apply_fill(*asset, *side, *qty);
                self.oms_mut().on_fill(*cloid, *qty); // reconcile believed resting state
            }
            MarketEvent::OwnOrderUpdate { .. } => {}
        }
    }

    /// Fold one own fill into the believed inventory.
    fn apply_fill(&mut self, asset: AssetId, side: Side, qty: Qty) {
        let inventory = self.inventories_mut().entry(asset).or_default();
        let signed = if side.is_buy() { qty.mantissa() } else { -qty.mantissa() };
        let position = SignedQty::from_mantissa(inventory.position().mantissa() + signed);
        *inventory = Inventory::new(position, inventory.basis());
    }

    /// The per-instrument inventory buffer the view borrows, indexed by `AssetId` to at least
    /// `min_len` (the feature buffer's length), gaps flat.
    fn inventory_buffer(&self, min_len: usize) -> Vec<Inventory> {
        let len = self
            .inventories()
            .keys()
            .map(|a| a.index() as usize + 1)
            .chain(std::iter::once(min_len))
            .max()
            .unwrap_or(0);
        let mut buffer = vec![Inventory::flat(); len];
        for (asset, inventory) in self.inventories() {
            buffer[asset.index() as usize] = *inventory;
        }
        buffer
    }

    /// Stages 7–8: gate each managed instrument's composed target (empty if it drew no
    /// intents — so vanished levels cancel) and diff it into a plan. Quoting is gated on a
    /// known mark, the risk price-sanity reference; cancels still flow.
    fn plans(
        &mut self,
        targets: &BTreeMap<AssetId, TargetBook>,
        features: &[Features],
    ) -> BTreeMap<AssetId, OrderPlan> {
        let assets = self.substrate().assets().collect::<Vec<AssetId>>();
        let mut approved: Vec<(AssetId, TargetBook)> = Vec::new();
        for asset in assets {
            let mut target = targets.get(&asset).cloned().unwrap_or_default();
            // No mark: do not quote, since risk needs it; cancels still flow.
            match features
                .get(asset.index() as usize)
                .and_then(Features::funding)
                .as_ref()
                .map(Funding::mark)
            {
                Some(mark) => {
                    self.risk()
                        .admit(&mut target, self.position(asset), mark, &self.limits());
                }
                None if !target.is_empty() => continue,
                None => {}
            }
            approved.push((asset, target));
        }
        approved
            .into_iter()
            .filter_map(|(asset, target)| {
                let plan = self.oms_mut().diff(asset, &target);
                (!plan.is_empty()).then_some((asset, plan))
            })
            .collect()
    }
}
