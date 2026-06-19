//! The composition operator: intents → one target book per instrument (ALLOCATOR §3–5).

use std::collections::{BTreeMap, VecDeque};

use base::*;

use crate::budget::Budget;
use crate::intent_buf::IntentBuf;
use crate::quote_intent::QuoteIntent;
use crate::target_book::TargetBook;
use crate::target_level::TargetLevel;

/// The deterministic, pure fold that composes every strategy's [`QuoteIntent`]s into one
/// [`TargetBook`] per instrument (ALLOCATOR §1). It runs the three pinned quote-composition
/// stages: **merge same-side** levels (§3.1), **net opposing** levels so the book never
/// self-crosses (§4.1, the primary self-trade defense), and **size under the shared budget**
/// (§3.3). Same inputs → same target book regardless of strategy evaluation order (§5).
///
/// Scope: this is the quote composition only. The stage-1 inventory blend and desired-drift
/// lean of §2, and the genuine same-level priority/weighting policy of §4.2, await their open
/// canon decisions — blend weights, reconciliation cadence, priority scheme (ALLOCATOR Open
/// questions); only the pinned rule that **reduce-only dominates** a merged level is applied
/// here. Same-side intents merge at exactly equal price (`merge_tol` of zero), the
/// degenerate-and-safe default until the merge tolerance is set. Taker intents
/// (`maker_only = false`) are excluded from the maker book (their budgeted path is §6).
#[derive(Clone, Copy, Debug, Default)]
pub struct Allocator;

impl Allocator {
    /// Compose all of this tick's intents into one target book per instrument, applying
    /// `budget` per instrument. Allocates working vectors for now; the engine wiring swaps in
    /// reused scratch (ALLOCATOR §5).
    pub fn compose(&self, intents: &IntentBuf, budget: &Budget) -> BTreeMap<AssetId, TargetBook> {
        let mut by_asset: BTreeMap<AssetId, Vec<QuoteIntent>> = BTreeMap::new();
        for intent in intents.iter().filter(|i| i.is_maker_only()) {
            by_asset.entry(intent.asset()).or_default().push(*intent);
        }
        by_asset
            .into_iter()
            .map(|(asset, group)| (asset, compose_instrument(&group, budget)))
            .collect()
    }
}

/// One instrument: merge each side, net the opposing region, then size under budget.
fn compose_instrument(intents: &[QuoteIntent], budget: &Budget) -> TargetBook {
    let (bids, asks) = uncross(
        merge_side(intents, Side::Bid),
        merge_side(intents, Side::Ask),
    );
    TargetBook::new(budget_side(bids, budget), budget_side(asks, budget))
}

/// Merge same-side intents at equal price into one level (summed size); the merged level is
/// reduce-only only if **every** contributor is (ALLOCATOR §3.1, §4.3 — a single
/// risk-increasing contributor makes the level risk-increasing). Returned best-first.
fn merge_side(intents: &[QuoteIntent], side: Side) -> Vec<TargetLevel> {
    let mut by_price: BTreeMap<i64, (i64, bool)> = BTreeMap::new();
    for intent in intents.iter().filter(|i| i.side() == side) {
        let level = by_price
            .entry(intent.price().mantissa())
            .or_insert((0, true));
        level.0 += intent.qty().mantissa();
        level.1 &= intent.is_reduce_only();
    }
    let mut levels: Vec<TargetLevel> = by_price
        .into_iter()
        .map(|(px, (sz, reduce))| {
            TargetLevel::new(Price::from_mantissa(px), Qty::from_mantissa(sz), reduce)
        })
        .collect();
    // Best-first: bids descending by price, asks ascending (BTreeMap gave ascending).
    if side == Side::Bid {
        levels.reverse();
    }
    levels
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
        let (bq, aq) = (bid.qty().mantissa(), ask.qty().mantissa());
        let net = bq - aq;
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
/// notional cap allow, dropping any level below the `$10` min-notional as unrealizable
/// (ALLOCATOR §3.3–3.4).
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

#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn usd(v: f64) -> Notional {
        Notional::of(px(v), qty(1.0))
    }

    fn intent(src: u16, side: Side, price: f64, size: f64) -> QuoteIntent {
        QuoteIntent::new(
            StrategyId::new(src),
            AssetId::new(0),
            side,
            Exec::new(px(price), qty(size)),
        )
    }

    fn compose(intents: &[QuoteIntent], budget: Budget) -> TargetBook {
        let mut buf = IntentBuf::new();
        intents.iter().for_each(|i| buf.push(*i));
        Allocator
            .compose(&buf, &budget)
            .remove(&AssetId::new(0))
            .unwrap_or_default()
    }

    fn fat() -> Budget {
        Budget::new(8, usd(1_000_000.0))
    }

    #[test]
    fn same_side_same_price_intents_merge_their_size() {
        let book = compose(
            &[
                intent(1, Side::Bid, 100.0, 2.0),
                intent(2, Side::Bid, 100.0, 3.0),
                intent(1, Side::Bid, 99.0, 1.0),
            ],
            fat(),
        );
        assert_eq!(book.bids().len(), 2);
        assert_eq!(book.bids()[0], TargetLevel::new(px(100.0), qty(5.0), false)); // merged 2+3, best-first
        assert_eq!(book.bids()[1].price(), px(99.0));
    }

    #[test]
    fn opposing_intents_net_and_never_self_cross() {
        // Bid 100×3 vs ask 100×2 lock against ourselves → residual bid 100×1, no ask.
        let book = compose(
            &[
                intent(1, Side::Bid, 100.0, 3.0),
                intent(2, Side::Ask, 100.0, 2.0),
            ],
            fat(),
        );
        assert_eq!(book.bids(), [TargetLevel::new(px(100.0), qty(1.0), false)]);
        assert!(book.asks().is_empty());
        assert!(!book.is_self_crossing());
    }

    #[test]
    fn fully_opposing_region_collapses_to_no_quote() {
        let book = compose(
            &[
                intent(1, Side::Bid, 100.0, 2.0),
                intent(2, Side::Ask, 100.0, 2.0),
            ],
            fat(),
        );
        assert!(book.is_empty());
    }

    #[test]
    fn reduce_only_merges_only_when_every_contributor_is() {
        // One reduce-only + one risk-increasing at the same level → risk-increasing.
        let mixed = compose(
            &[
                intent(1, Side::Bid, 100.0, 1.0).reduce_only(),
                intent(2, Side::Bid, 100.0, 1.0),
            ],
            fat(),
        );
        assert!(!mixed.bids()[0].is_reduce_only());
        // Both reduce-only → reduce-only.
        let both = compose(
            &[
                intent(1, Side::Bid, 100.0, 1.0).reduce_only(),
                intent(2, Side::Bid, 100.0, 1.0).reduce_only(),
            ],
            fat(),
        );
        assert!(both.bids()[0].is_reduce_only());
    }

    #[test]
    fn budget_caps_levels_and_drops_sub_min_notional() {
        // Three bid levels but a 2-level cap keeps the two best (highest) prices.
        let capped = compose(
            &[
                intent(1, Side::Bid, 100.0, 1.0),
                intent(1, Side::Bid, 99.0, 1.0),
                intent(1, Side::Bid, 98.0, 1.0),
            ],
            Budget::new(2, usd(1_000_000.0)),
        );
        assert_eq!(capped.bids().len(), 2);
        assert_eq!(capped.bids()[0].price(), px(100.0));
        assert_eq!(capped.bids()[1].price(), px(99.0));
        // A $5 level (price 100 × 0.05) is below the $10 min-notional and is dropped.
        let tiny = compose(&[intent(1, Side::Bid, 100.0, 0.05)], fat());
        assert!(tiny.is_empty());
    }

    #[test]
    fn taker_intents_are_excluded_from_the_maker_book() {
        let book = compose(&[intent(1, Side::Bid, 100.0, 1.0).taking()], fat());
        assert!(book.is_empty());
    }

    #[test]
    fn composition_is_order_independent() {
        let a = [
            intent(1, Side::Bid, 100.0, 2.0),
            intent(2, Side::Ask, 101.0, 1.0),
        ];
        let b = [
            intent(2, Side::Ask, 101.0, 1.0),
            intent(1, Side::Bid, 100.0, 2.0),
        ];
        assert_eq!(compose(&a, fat()), compose(&b, fat()));
    }
}
