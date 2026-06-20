//! The default composition operator: net opposing, merge same-side, size under budget (ALLOCATOR §3–5).

use std::collections::{BTreeMap, VecDeque};

use base::*;

use crate::allocator::Allocator;
use crate::allocator::Budget;
use crate::allocator::ConflictPolicy;
use crate::allocator::SumMerge;
use crate::framework::IntentBuf;
use crate::framework::QuoteIntent;

/// The default [`Allocator`]: the deterministic, pure fold that composes intents into one
/// [`TargetBook`] per instrument (ALLOCATOR §3–5). It runs the three pinned quote-composition
/// stages — **merge same-side** levels via its [`ConflictPolicy`] (§3.1), **net opposing**
/// levels so the book never self-crosses (§4.1, the primary self-trade defense), and **size
/// under the shared budget** (§3.3). Same inputs → same target book regardless of strategy
/// evaluation order (§5).
///
/// Scope: quote composition only. The stage-1 inventory blend + desired-drift lean (§2) await
/// their open canon decisions; the genuine same-level priority/weighting (§4.2) lives behind
/// the [`ConflictPolicy`] seam (default [`SumMerge`]). Same-side intents merge at exactly equal
/// price (`merge_tol` of zero) until the merge tolerance is set; taker intents
/// (`maker_only = false`) are excluded from the maker book (their budgeted path is §6).
#[derive(Clone, Copy, Debug)]
pub struct Portfolio<P = SumMerge> {
    policy: P,
}

impl Default for Portfolio<SumMerge> {
    fn default() -> Self {
        Self::new(SumMerge)
    }
}

impl<P> Portfolio<P>
where
    P: ConflictPolicy,
{
    /// A portfolio with an explicit same-level conflict policy.
    pub fn new(policy: P) -> Self {
        Self { policy }
    }

    /// One instrument: merge each side, net the opposing region, then size under budget.
    fn compose_instrument(&self, intents: &[QuoteIntent], budget: &Budget) -> TargetBook {
        let (bids, asks) = uncross(
            self.merge_side(intents, Side::Bid),
            self.merge_side(intents, Side::Ask),
        );
        TargetBook::new(budget_side(bids, budget), budget_side(asks, budget))
    }

    /// Merge same-side intents at equal price into one level via the conflict policy, returned
    /// best-first (ALLOCATOR §3.1).
    fn merge_side(&self, intents: &[QuoteIntent], side: Side) -> Vec<TargetLevel> {
        let mut by_price: BTreeMap<i64, Vec<QuoteIntent>> = BTreeMap::new();
        for intent in intents.iter().filter(|i| i.side() == side) {
            by_price
                .entry(intent.price().mantissa())
                .or_default()
                .push(*intent);
        }
        let mut levels: Vec<TargetLevel> = by_price
            .into_iter()
            .map(|(px, group)| {
                let (size, reduce) = self.policy.resolve(&group);
                TargetLevel::new(Pxx::from_mantissa(px), size, reduce)
            })
            .collect();
        // Best-first: bids descending by price, asks ascending (BTreeMap gave ascending).
        if side == Side::Bid {
            levels.reverse();
        }
        levels
    }
}

impl<P> Allocator for Portfolio<P>
where
    P: ConflictPolicy,
{
    fn compose(&self, intents: &IntentBuf, budget: &Budget) -> BTreeMap<AssetId, TargetBook> {
        let mut by_asset: BTreeMap<AssetId, Vec<QuoteIntent>> = BTreeMap::new();
        for intent in intents.iter().filter(|i| i.is_maker_only()) {
            by_asset.entry(intent.asset()).or_default().push(*intent);
        }
        by_asset
            .into_iter()
            .map(|(asset, group)| (asset, self.compose_instrument(&group, budget)))
            .collect()
    }
}

/// Net opposing levels at compose time (ALLOCATOR §4.1): while the best bid locks or crosses
/// the best ask, cancel the overlapping size from the touch outward (FIFO), leaving only the
/// residual side. A fully-opposing region collapses to no quote. Inputs are best-first.
fn uncross(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>) -> (Vec<TargetLevel>, Vec<TargetLevel>) {
    let mut bids = VecDeque::from(bids);
    let mut asks = VecDeque::from(asks);
    while let (Some(bid), Some(ask)) = (bids.front().copied(), asks.front().copied()) {
        if bid.price() < ask.price() {
            break; // no lock/cross: the book is clean from here out
        }
        let net = bid.qty().mantissa() - ask.qty().mantissa();
        bids.pop_front();
        asks.pop_front();
        match net.signum() {
            1 => bids.push_front(TargetLevel::new(
                bid.price(),
                Qty::from_mantissa(net),
                bid.is_reduce_only(),
            )),
            -1 => asks.push_front(TargetLevel::new(
                ask.price(),
                Qty::from_mantissa(-net),
                ask.is_reduce_only(),
            )),
            _ => {} // exactly opposing → both cancel, emit neither
        }
    }
    (bids.into(), asks.into())
}

/// Size one side under the budget: keep levels best-first while the level cap and the running
/// notional cap allow, dropping any level below the `$10` min-notional (ALLOCATOR §3.3–3.4).
fn budget_side(levels: Vec<TargetLevel>, budget: &Budget) -> Vec<TargetLevel> {
    let mut kept = Vec::new();
    let mut notional = 0i128;
    for level in levels {
        if kept.len() == budget.max_levels() {
            break;
        }
        let n = level.notional();
        if n < MIN_NOTIONAL_USD {
            continue;
        }
        if notional + n.mantissa() > budget.max_notional().mantissa() {
            break;
        }
        notional += n.mantissa();
        kept.push(level);
    }
    kept
}
