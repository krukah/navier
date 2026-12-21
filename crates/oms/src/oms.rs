//! The target-book → `OrderPlan` diff.

use std::collections::BTreeMap;

use base::*;
use venue::{OrderAction, OrderPlan, PlaceOrder};

use crate::resting_order::RestingOrder;

/// Tracks believed resting orders by [`Cloid`] and diffs a risk-approved target book into the
/// minimal [`OrderPlan`]: cancel orders with no target, place new levels, `batchModify` levels
/// drifted outside the no-churn band, and leave in-band levels alone to keep queue position.
/// Deterministic, and optimistic on emit, so re-diffing the same target yields an empty plan.
/// `cloid`s come from a monotonic counter.
pub struct Oms {
    believed: BTreeMap<Cloid, RestingOrder>,
    next_cloid: u128,
    pxx_tol: i64,
    sz_tol: i64,
}

impl Oms {
    /// An OMS with no believed orders and the no-churn tolerance band `(pxx_tol, sz_tol)`: a matched
    /// level within both is left untouched. Non-zero by design, else the book churns every tick.
    #[must_use]
    pub fn new(pxx_tol: Pxx, sz_tol: Qty) -> Self {
        Self {
            believed: BTreeMap::new(),
            next_cloid: 0,
            pxx_tol: pxx_tol.mantissa(),
            sz_tol: sz_tol.mantissa(),
        }
    }

    /// How many orders the OMS believes are resting (across all instruments).
    #[must_use]
    pub fn resting_count(&self) -> usize {
        self.believed.len()
    }

    /// The believed resting orders, in cloid order.
    pub fn resting(&self) -> impl Iterator<Item = RestingOrder> + '_ {
        self.believed().values().copied()
    }

    /// The believed resting order named `cloid`, if any.
    #[must_use]
    pub fn resting_order(&self, cloid: Cloid) -> Option<RestingOrder> {
        self.believed().get(&cloid).copied()
    }

    /// Seed the cloid cursor so this process's cloids never collide with a prior session's orders
    /// (cloids are unique per account). Live seeds from the wall clock; `sim`/tests leave it at 0.
    pub fn seed_cloids(&mut self, seed: u128) {
        *self.next_cloid_mut() = seed;
    }

    /// Reconcile a fill (looped back from `userFills`): shrink the order's resting size, dropping it
    /// once fully filled. An unknown `cloid` (manual or already reconciled) is ignored.
    pub fn on_fill(&mut self, cloid: Cloid, qty: Qty) {
        if let Some(order) = self.believed().get(&cloid).copied() {
            match order.fill(qty) {
                Some(remaining) => self.believed_mut().insert(cloid, remaining),
                None => self.believed_mut().remove(&cloid),
            };
        }
    }

    /// Reconcile a venue rejection: drop the order the diff believed it placed, so the next diff sees
    /// the rung unfilled and places it afresh. An unknown `cloid` is ignored.
    pub fn on_reject(&mut self, cloid: Cloid) {
        self.believed_mut().remove(&cloid);
    }

    /// Diff one instrument's approved target book against believed state, returning the
    /// minimal plan and updating believed state optimistically. An empty plan is the
    /// no-churn steady state.
    pub fn diff(&mut self, asset: AssetId, target: &TargetBook) -> OrderPlan {
        let mut places = Vec::new();
        let mut modifies = Vec::new();
        let mut cancels = Vec::new();
        for side in [Side::Bid, Side::Ask] {
            self.diff_side(asset, side, target.side(side), &mut places, &mut modifies, &mut cancels);
        }
        // Cancels first (free budget/open-order headroom), then requotes, then new levels.
        let mut actions = Vec::new();
        if !cancels.is_empty() {
            actions.push(OrderAction::CancelByCloid(cancels));
        }
        if !modifies.is_empty() {
            actions.push(OrderAction::BatchModify(modifies));
        }
        if !places.is_empty() {
            actions.push(OrderAction::Place(places));
        }
        OrderPlan::new(actions)
    }

    fn diff_side(
        &mut self,
        asset: AssetId,
        side: Side,
        targets: &[TargetLevel],
        places: &mut Vec<PlaceOrder>,
        modifies: &mut Vec<PlaceOrder>,
        cancels: &mut Vec<Cloid>,
    ) {
        let mut believed = self.resting_on(asset, side);
        // Targets arrive best-first; believed sorted to match, pairing by rung.
        let paired = targets.len().min(believed.len());
        for (target, order) in targets.iter().zip(&believed) {
            if !self.in_band(*target, *order) {
                let cloid = order.cloid(); // keep the cloid: batchModify is atomic replace
                modifies.push(Self::place(cloid, asset, side, *target));
                self.believed_mut()
                    .insert(cloid, RestingOrder::new(cloid, asset, side, target.exec()));
            }
        }
        for target in &targets[paired..] {
            let cloid = self.alloc_cloid();
            places.push(Self::place(cloid, asset, side, *target));
            self.believed_mut()
                .insert(cloid, RestingOrder::new(cloid, asset, side, target.exec()));
        }
        for order in believed.drain(paired..) {
            cancels.push(order.cloid());
            self.believed_mut().remove(&order.cloid());
        }
    }

    /// Believed orders for `asset`/`side`, best-first (bids descending, asks ascending), with
    /// `Cloid` as the deterministic tie-break.
    fn resting_on(&self, asset: AssetId, side: Side) -> Vec<RestingOrder> {
        let mut orders = self
            .believed()
            .values()
            .copied()
            .filter(|o| o.asset() == asset && o.side() == side)
            .collect::<Vec<RestingOrder>>();
        orders.sort_by_key(|o| {
            let px = o.exec().price().mantissa();
            let ranked = if side == Side::Bid { -px } else { px };
            (ranked, o.cloid().get())
        });
        orders
    }

    /// Whether a target level and a believed order are within the no-churn band on both price
    /// and size.
    fn in_band(&self, target: TargetLevel, order: RestingOrder) -> bool {
        let dpx = (target.price().mantissa() - order.exec().price().mantissa()).abs();
        let dsz = (target.qty().mantissa() - order.exec().qty().mantissa()).abs();
        dpx <= self.pxx_tol() && dsz <= self.sz_tol()
    }

    /// A maker (`Alo`) place/replace line for one target level, named by `cloid`.
    fn place(cloid: Cloid, asset: AssetId, side: Side, target: TargetLevel) -> PlaceOrder {
        PlaceOrder::new(asset, side, target.exec(), cloid, target.is_reduce_only())
    }

    fn alloc_cloid(&mut self) -> Cloid {
        // Pre-increment so cloids start at 1: the venue rejects a zero cloid.
        *self.next_cloid_mut() += 1;
        Cloid::new(self.next_cloid())
    }

    const fn believed(&self) -> &BTreeMap<Cloid, RestingOrder> {
        &self.believed
    }

    fn believed_mut(&mut self) -> &mut BTreeMap<Cloid, RestingOrder> {
        &mut self.believed
    }

    const fn next_cloid(&self) -> u128 {
        self.next_cloid
    }

    fn next_cloid_mut(&mut self) -> &mut u128 {
        &mut self.next_cloid
    }

    const fn pxx_tol(&self) -> i64 {
        self.pxx_tol
    }

    const fn sz_tol(&self) -> i64 {
        self.sz_tol
    }
}
