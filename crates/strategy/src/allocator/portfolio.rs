//! The default composition operator: net opposing, merge same-side, size under budget.

use std::collections::{BTreeMap, VecDeque};

use base::*;

use crate::allocator::Allocator;
use crate::allocator::Budget;
use crate::allocator::ConflictPolicy;
use crate::allocator::SumMerge;
use crate::framework::IntentBuf;
use crate::framework::QuoteIntent;

/// The default [`Allocator`]: a pure fold that **merges same-side** levels at equal price via its
/// [`ConflictPolicy`], **nets opposing** levels so the book never self-crosses (the primary
/// self-trade defense), and **sizes under the budget**, into one [`TargetBook`] per instrument.
/// Same inputs give the same book regardless of strategy order. Taker intents are excluded
/// from the maker book; the inventory blend and drift lean are not built yet.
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
        let (bids, asks) = Self::uncross(self.merge_side(intents, Side::Bid), self.merge_side(intents, Side::Ask));
        TargetBook::new(budget.fit(bids), budget.fit(asks))
    }

    /// Merge same-side intents at equal price into one level via the conflict policy, returned
    /// best-first.
    fn merge_side(&self, intents: &[QuoteIntent], side: Side) -> Vec<TargetLevel> {
        let mut by_price: BTreeMap<i64, Vec<QuoteIntent>> = BTreeMap::new();
        for intent in intents.iter().filter(|i| i.side() == side) {
            by_price.entry(intent.price().mantissa()).or_default().push(*intent);
        }
        let mut levels = by_price
            .into_iter()
            .map(|(px, group)| {
                let (size, reduce) = self.policy().resolve(&group);
                TargetLevel::new(Pxx::from_mantissa(px), size, reduce)
            })
            .collect::<Vec<TargetLevel>>();
        // Best-first: bids descending by price, asks ascending (BTreeMap gave ascending).
        if side == Side::Bid {
            levels.reverse();
        }
        levels
    }

    /// Net opposing levels: while the best bid locks or crosses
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
            // Exactly opposing levels cancel and emit neither.
            match net.signum() {
                1 => bids.push_front(TargetLevel::new(bid.price(), Qty::from_mantissa(net), bid.is_reduce_only())),
                -1 => asks.push_front(TargetLevel::new(ask.price(), Qty::from_mantissa(-net), ask.is_reduce_only())),
                _ => {}
            }
        }
        (bids.into(), asks.into())
    }

    const fn policy(&self) -> &P {
        &self.policy
    }
}

impl<P> Allocator for Portfolio<P>
where
    P: ConflictPolicy,
{
    fn compose(&self, intents: &IntentBuf, budget: &Budget) -> BTreeMap<AssetId, TargetBook> {
        let mut by_asset: BTreeMap<AssetId, Vec<QuoteIntent>> = BTreeMap::new();
        for intent in intents.iter().copied().filter(QuoteIntent::is_maker_only) {
            by_asset.entry(intent.asset()).or_default().push(intent);
        }
        by_asset
            .into_iter()
            .map(|(asset, group)| (asset, self.compose_instrument(&group, budget)))
            .collect()
    }
}
