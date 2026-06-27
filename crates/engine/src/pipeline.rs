//! The full engine spin loop: `book → signal → strategy → allocator → risk → oms → plan`.

use std::collections::BTreeMap;

use base::*;
use oms::Oms;
use risk::{Limits, RiskGate};
use signal::{
    CDF, EwmaVol, ExpDecay, Features, LevelWeights, Normal, Snapshot, Substrate, SubstrateConfig,
    VolEstimator,
};
use strategy::{Allocator, Budget, IntentBuf, Inventory, InventoryView, Portfolio, Strategy};
use venue::{MarketEvent, OrderPlan};

/// The full decision pipeline (RUNTIME §3): folds a batch of [`MarketEvent`]s through the
/// shared signal [`Substrate`] (book reconstruction + every accumulator), the enabled
/// strategies, the Allocator, the risk gate, and the OMS diff, emitting one minimal
/// [`OrderPlan`] per instrument that changed.
///
/// The substrate is the *same* code `sim` replays through, so live and replay fold signals
/// identically (parity, ADR-0003). Generic over every seam it composes (CONVENTIONS §11): the
/// [`Strategy`] type `S` (a homogeneous fleet for now — heterogeneous MM+CARRY+PREDICTION
/// composition needs dynamic dispatch and lands when those families do), the [`Allocator`] `A`
/// (default [`Portfolio`]), and the signal [`Substrate`]'s policy families `W`/`C`/`E`
/// (depth weights / VPIN distribution / σ estimator — defaults `ExpDecay`/`Normal`/
/// `EwmaVol`). Default type params keep every default call site (`Pipeline<S>`, `Pipeline::new`)
/// unchanged. Allocates per-tick scratch for now; the pinned busy-spin thread, the egress ring,
/// and steady-state buffer reuse are later runtime work.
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

impl<S> Pipeline<S, Portfolio, ExpDecay, Normal, EwmaVol>
where
    S: Strategy,
{
    /// Wire the pipeline from its strategies, the per-instrument composition [`Budget`], the
    /// risk [`Limits`], and the [`Oms`], with the default [`Portfolio`] allocator and the
    /// default signal config + policy families (SIGNALS §10 priors).
    pub fn new(strategies: Vec<S>, budget: Budget, limits: Limits, oms: Oms) -> Self {
        Self::with_config(strategies, budget, limits, oms, SubstrateConfig::default())
    }

    /// As [`Pipeline::new`], but with an explicit signal [`SubstrateConfig`] — e.g. one loaded
    /// from the calibration artifact (`config/calibration.toml`) instead of the §10 priors.
    pub fn with_config(
        strategies: Vec<S>,
        budget: Budget,
        limits: Limits,
        oms: Oms,
        config: SubstrateConfig,
    ) -> Self {
        Self::with_components(
            strategies,
            budget,
            limits,
            oms,
            Portfolio::default(),
            Substrate::new(config),
        )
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
    /// families). Both stay swappable behind their seams (CONVENTIONS §11); [`Portfolio`] + the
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
        self.inventories
            .get(&asset)
            .map_or(SignedQty::zero(), |i| i.position())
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
        let (fair, features) = self.substrate.materialize(now);
        let inventory = self.inventory_buffer(features.len());
        let snapshot = Snapshot::new(&fair, now).with_features(&features);
        let view = InventoryView::new(&inventory);
        self.intents.clear();
        for strategy in self.strategies.iter_mut() {
            strategy.on_features(&snapshot, &view, &mut self.intents);
        }
        let targets = self.allocator.compose(&self.intents, &self.budget);
        self.plans(targets, &features)
    }

    /// Reconcile a venue rejection into the OMS (looped back from the post-response via the feedback
    /// ring): drop the optimistically-believed order so the next fold re-places its target rung
    /// (OMS §6). The spinner drains these before folding the event batch.
    pub fn on_reject(&mut self, cloid: Cloid) {
        self.oms.on_reject(cloid);
    }

    /// Overwrite the believed inventory for `asset` with the authoritative `position` from the
    /// control plane's `clearinghouseState` poll (looped in via the feedback ring). This is the
    /// source of truth — it seeds inventory at startup and corrects any drift the low-latency
    /// fill-fold accrued across a reconnect (MM_SKEW_HANDOFF Feature A). `avg_entry` is preserved
    /// (not needed for linear skew); the per-fill fold keeps running between polls.
    pub fn set_inventory(&mut self, asset: AssetId, position: SignedQty) {
        let entry = self.inventories.entry(asset).or_default();
        *entry = Inventory::new(position, entry.avg_entry());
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
                self.substrate.apply_snapshot(*asset, bids, asks, *t_mono);
            }
            MarketEvent::Bbo {
                asset,
                bid,
                ask,
                t_mono,
            } => {
                self.substrate.apply_bbo(*asset, *bid, *ask, *t_mono);
            }
            MarketEvent::Trade { trade, t_mono } => {
                self.substrate
                    .apply_trade(trade.asset, trade.aggressor, trade.exec, *t_mono);
            }
            MarketEvent::FundingCtx {
                asset,
                oracle,
                mark,
                funding,
                ..
            } => {
                self.substrate
                    .apply_funding(*asset, *oracle, *mark, *funding);
            }
            MarketEvent::OwnFill {
                asset,
                cloid,
                side,
                qty,
                ..
            } => {
                self.apply_fill(*asset, *side, *qty);
                self.oms.on_fill(*cloid, *qty); // reconcile believed resting state (OMS §6)
            }
            MarketEvent::OwnOrderUpdate { .. } => {}
        }
    }

    /// Fold one own fill into the believed inventory (RUNTIME §3 step 4).
    fn apply_fill(&mut self, asset: AssetId, side: Side, qty: Qty) {
        let inventory = self.inventories.entry(asset).or_default();
        let signed = if side.is_buy() {
            qty.mantissa()
        } else {
            -qty.mantissa()
        };
        let position = SignedQty::from_mantissa(inventory.position().mantissa() + signed);
        *inventory = Inventory::new(position, inventory.avg_entry());
    }

    /// The per-instrument inventory buffer the view borrows, indexed by `AssetId` to at least
    /// `min_len` (the feature buffer's length), gaps flat.
    fn inventory_buffer(&self, min_len: usize) -> Vec<Inventory> {
        let len = self
            .inventories
            .keys()
            .map(|a| a.index() as usize + 1)
            .chain(std::iter::once(min_len))
            .max()
            .unwrap_or(0);
        let mut buffer = vec![Inventory::flat(); len];
        for (asset, inventory) in &self.inventories {
            buffer[asset.index() as usize] = *inventory;
        }
        buffer
    }

    /// Stages 7–8: gate each managed instrument's composed target (empty if it drew no
    /// intents — so vanished levels cancel) and diff it into a plan. Quoting is gated on a
    /// known mark, the risk price-sanity reference (RISK §2.1); cancels still flow.
    fn plans(
        &mut self,
        targets: BTreeMap<AssetId, TargetBook>,
        features: &[Features],
    ) -> BTreeMap<AssetId, OrderPlan> {
        let assets: Vec<AssetId> = self.substrate.assets().collect();
        let mut approved: Vec<(AssetId, TargetBook)> = Vec::new();
        for asset in assets {
            let mut target = targets.get(&asset).cloned().unwrap_or_default();
            match features
                .get(asset.index() as usize)
                .and_then(Features::funding)
                .map(|f| f.mark())
            {
                Some(mark) => {
                    self.risk
                        .admit(&mut target, self.position(asset), mark, &self.limits);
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
}
