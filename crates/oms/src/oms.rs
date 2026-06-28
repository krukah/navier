//! The target-book → `OrderPlan` diff (OMS §3–4).

use std::collections::BTreeMap;

use base::*;
use venue::{OrderAction, OrderPlan, PlaceOrder};

use crate::resting_order::RestingOrder;

/// Tracks believed resting orders by [`Cloid`] and diffs a risk-approved target book into the
/// **minimal** [`OrderPlan`] that moves believed state to the target (OMS §4): cancel orders
/// with no target level, place genuinely-new levels, `batchModify` matched levels whose price
/// or size drifted outside the no-churn tolerance band, and leave in-band levels untouched —
/// the steady-state path that conserves queue position and rate-limit budget (OMS §4.1).
///
/// Deterministic: same `(target, believed, tolerances)` → same plan (OMS §4.3). The diff
/// updates believed state optimistically on emit, so re-diffing the same target yields an
/// empty plan; the authoritative correction is reconciliation from acks/fills (OMS §6),
/// deferred — as are the `OrderState` machine (§2), rate-budget shedding (§5), and the
/// adopt-vs-cancel reconnect recovery (§6.1). `cloid`s come from a monotonic counter (the
/// exact derivation is OMS §3 Open).
pub struct Oms {
    believed: BTreeMap<Cloid, RestingOrder>,
    next_cloid: u128,
    pxx_tol: i64,
    sz_tol: i64,
}

impl Oms {
    /// An OMS with no believed orders and the no-churn tolerance band `(pxx_tol, sz_tol)` — a
    /// matched level within both bands is left untouched (OMS §4.1; non-zero by design, else
    /// the book churns on every microprice tick). Tolerances are injected config.
    pub fn new(pxx_tol: Pxx, sz_tol: Qty) -> Self {
        Self {
            believed: BTreeMap::new(),
            next_cloid: 0,
            pxx_tol: pxx_tol.mantissa(),
            sz_tol: sz_tol.mantissa(),
        }
    }

    /// How many orders the OMS believes are resting (across all instruments).
    pub fn resting_count(&self) -> usize {
        self.believed.len()
    }

    /// Seed the cloid cursor so a process's cloids never collide with a prior session's still-resting
    /// or recently-filled orders (HL cloids are unique per account; a collision would let a stale
    /// fill/order corrupt belief). The live app seeds from the wall clock at startup; `sim`/tests
    /// leave it at 0 for deterministic replay.
    pub fn seed_cloids(&mut self, seed: u128) {
        self.next_cloid = seed;
    }

    /// Reconcile a fill against believed state (OMS §6): shrink the filled order's remaining
    /// resting size, dropping it once fully filled. The venue is authoritative — this corrects the
    /// optimistic belief that an order rests in full until cancelled/modified. Looped back from
    /// `userFills` via the ingress ring; an unknown `cloid` (a manual or already-reconciled order)
    /// is ignored, never a panic (CONVENTIONS §2).
    pub fn on_fill(&mut self, cloid: Cloid, qty: Qty) {
        if let Some(order) = self.believed.get(&cloid).copied() {
            match order.fill(qty) {
                Some(remaining) => self.believed.insert(cloid, remaining),
                None => self.believed.remove(&cloid),
            };
        }
    }

    /// Reconcile a venue **rejection** against believed state (OMS §6): drop the order the diff
    /// optimistically believed it had placed/modified but the venue refused (bad cloid, tick, a
    /// post-only cross, …). Without this a rejected order stays believed-resting forever and the
    /// diff never re-places it; dropping it means the next diff sees the target rung as unfilled and
    /// places it afresh. Looped back from the post-response via the feedback ring; an unknown `cloid`
    /// is ignored, never a panic (CONVENTIONS §2).
    pub fn on_reject(&mut self, cloid: Cloid) {
        self.believed.remove(&cloid);
    }

    /// Diff one instrument's approved target book against believed state, returning the
    /// minimal plan and updating believed state optimistically. An empty plan is the
    /// no-churn steady state (OMS §4.1).
    pub fn diff(&mut self, asset: AssetId, target: &TargetBook) -> OrderPlan {
        let mut places = Vec::new();
        let mut modifies = Vec::new();
        let mut cancels = Vec::new();
        for side in [Side::Bid, Side::Ask] {
            self.diff_side(
                asset,
                side,
                target.side(side),
                &mut places,
                &mut modifies,
                &mut cancels,
            );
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
        OrderPlan { actions }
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
        // Targets arrive best-first; believed sorted to match, pairing by rung (§4.1).
        let paired = targets.len().min(believed.len());
        for (target, order) in targets.iter().zip(&believed) {
            if !self.in_band(*target, *order) {
                let cloid = order.cloid(); // keep the cloid: batchModify is atomic replace
                modifies.push(place(cloid, asset, side, *target));
                self.believed
                    .insert(cloid, RestingOrder::new(cloid, asset, side, target.exec()));
            }
        }
        for target in &targets[paired..] {
            let cloid = self.alloc_cloid();
            places.push(place(cloid, asset, side, *target));
            self.believed
                .insert(cloid, RestingOrder::new(cloid, asset, side, target.exec()));
        }
        for order in believed.drain(paired..) {
            cancels.push(order.cloid());
            self.believed.remove(&order.cloid());
        }
    }

    /// Believed orders for `asset`/`side`, best-first (bids descending, asks ascending), with
    /// `Cloid` as the deterministic tie-break.
    fn resting_on(&self, asset: AssetId, side: Side) -> Vec<RestingOrder> {
        let mut orders: Vec<RestingOrder> = self
            .believed
            .values()
            .copied()
            .filter(|o| o.asset() == asset && o.side() == side)
            .collect();
        orders.sort_by_key(|o| {
            let px = o.exec().price().mantissa();
            let ranked = if side == Side::Bid { -px } else { px };
            (ranked, o.cloid().get())
        });
        orders
    }

    /// Whether a target level and a believed order are within the no-churn band on both price
    /// and size (OMS §4.1, case D).
    fn in_band(&self, target: TargetLevel, order: RestingOrder) -> bool {
        let dpx = (target.price().mantissa() - order.exec().price().mantissa()).abs();
        let dsz = (target.qty().mantissa() - order.exec().qty().mantissa()).abs();
        dpx <= self.pxx_tol && dsz <= self.sz_tol
    }

    fn alloc_cloid(&mut self) -> Cloid {
        // Pre-increment: cloids start at 1. HL rejects a zero cloid ("A nonzero cloid is required
        // for each order"), so the cursor must never hand out 0.
        self.next_cloid += 1;
        Cloid::new(self.next_cloid)
    }
}

/// A maker (`Alo`) place/replace line for one target level, named by `cloid`.
fn place(cloid: Cloid, asset: AssetId, side: Side, target: TargetLevel) -> PlaceOrder {
    PlaceOrder {
        asset,
        side,
        exec: target.exec(),
        cloid,
        reduce_only: target.is_reduce_only(),
    }
}

// kept inline: exercises private `Oms::believed`
#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn level(price: f64, size: f64) -> TargetLevel {
        TargetLevel::new(px(price), qty(size), false)
    }

    fn book(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>) -> TargetBook {
        TargetBook::new(bids, asks)
    }

    /// A tight band: 0.01 price, 0.001 size.
    fn oms() -> Oms {
        Oms::new(px(0.01), qty(0.001))
    }

    const BTC: AssetId = AssetId::new(0);

    fn count(plan: &OrderPlan, which: fn(&OrderAction) -> Option<usize>) -> usize {
        plan.actions.iter().filter_map(which).sum()
    }

    fn places(a: &OrderAction) -> Option<usize> {
        matches!(a, OrderAction::Place(_)).then(|| match a {
            OrderAction::Place(v) => v.len(),
            _ => 0,
        })
    }

    fn modifies(a: &OrderAction) -> Option<usize> {
        matches!(a, OrderAction::BatchModify(_)).then(|| match a {
            OrderAction::BatchModify(v) => v.len(),
            _ => 0,
        })
    }

    fn cancels(a: &OrderAction) -> Option<usize> {
        matches!(a, OrderAction::CancelByCloid(_)).then(|| match a {
            OrderAction::CancelByCloid(v) => v.len(),
            _ => 0,
        })
    }

    #[test]
    fn a_drift_outside_the_band_is_a_batch_modify_keeping_the_cloid() {
        let mut oms = oms();
        oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![]));
        let cloid = oms.believed.keys().next().copied().unwrap();
        // Move the bid 100.0 → 99.5 (outside the 0.01 band): one modify, no place/cancel.
        let plan = oms.diff(BTC, &book(vec![level(99.5, 1.0)], vec![]));
        assert_eq!(count(&plan, modifies), 1);
        assert_eq!(count(&plan, places) + count(&plan, cancels), 0);
        // The cloid is preserved (atomic replace), and there is still one resting order.
        assert!(oms.believed.contains_key(&cloid));
        assert_eq!(oms.resting_count(), 1);
    }

    #[test]
    fn a_partial_fill_shrinks_the_believed_size_then_a_full_fill_drops_it() {
        let mut oms = oms();
        oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![]));
        let cloid = *oms.believed.keys().next().unwrap();
        oms.on_fill(cloid, qty(0.4)); // 0.4 of 1.0 → still resting at 0.6
        assert_eq!(oms.resting_count(), 1);
        assert_eq!(oms.believed[&cloid].exec().qty(), qty(0.6));
        oms.on_fill(cloid, qty(0.6)); // the rest fills → gone
        assert_eq!(oms.resting_count(), 0);
    }

    #[test]
    fn a_fill_for_an_unknown_cloid_is_ignored() {
        let mut oms = oms();
        oms.on_fill(Cloid::new(999), qty(1.0));
        assert_eq!(oms.resting_count(), 0);
    }

    #[test]
    fn a_rejected_order_is_dropped_then_re_placed_on_the_next_diff() {
        let mut oms = oms();
        oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![]));
        let cloid = *oms.believed.keys().next().unwrap();
        // Re-diffing the same target is the no-churn steady state: nothing to do.
        let steady = oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![]));
        assert_eq!(steady.actions.len(), 0);
        // The venue rejected it → drop the believed order.
        oms.on_reject(cloid);
        assert_eq!(oms.resting_count(), 0);
        // Now the same target rung looks unfilled, so the next diff re-places it (fresh cloid).
        let plan = oms.diff(BTC, &book(vec![level(100.0, 1.0)], vec![]));
        assert_eq!(count(&plan, places), 1);
        assert_eq!(oms.resting_count(), 1);
        assert!(!oms.believed.contains_key(&cloid)); // a fresh cloid, not the rejected one
    }

    #[test]
    fn a_reject_for_an_unknown_cloid_is_ignored() {
        let mut oms = oms();
        oms.on_reject(Cloid::new(999));
        assert_eq!(oms.resting_count(), 0);
    }
}
