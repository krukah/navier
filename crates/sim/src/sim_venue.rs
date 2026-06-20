//! The in-memory matching venue for backtests (RESEARCH §2–3): tracks our own resting orders
//! and fills them against the replayed public trade tape, with no-look-ahead action latency.

use std::collections::BTreeMap;

use base::{AssetId, Cloid, Level, MonoInstant, Price, Qty, Side};
use venue::{MarketEvent, OrderAction, OrderPlan, PlaceOrder, Trade};

use crate::fill_model::FillModel;
use crate::immediate_fill::ImmediateFill;
use crate::latency_model::LatencyModel;
use crate::maker_fill::MakerFill;

/// Which fill model the venue builds for each placed order: the conservative FIFO-back
/// [`MakerFill`](crate::MakerFill) lower bound, or the optimistic [`ImmediateFill`](crate::ImmediateFill)
/// upper bound — the bracket on fill probability (RESEARCH §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FillKind {
    /// FIFO-back maker queue — the conservative lower bound (default).
    #[default]
    Maker,
    /// Fills the whole order on the first reaching trade — the optimistic upper bound.
    Immediate,
}

impl FillKind {
    /// Build a fresh per-order fill model. `queue_ahead` is the resting size ahead of us at
    /// submit (ignored by [`ImmediateFill`](crate::ImmediateFill)).
    fn build(self, side: Side, price: Price, queue_ahead: Qty, size: Qty) -> Box<dyn FillModel> {
        match self {
            FillKind::Maker => Box::new(MakerFill::new(side, price, queue_ahead, size)),
            FillKind::Immediate => Box::new(ImmediateFill::new(side, price, size)),
        }
    }
}

/// One of our resting orders in the sim, keyed by [`Cloid`].
struct RestingSim {
    asset: AssetId,
    side: Side,
    price: Price,
    fill: Box<dyn FillModel>,
    live_at: MonoInstant,
}

/// An in-memory venue that matches our resting orders against the replayed trade tape. Applies
/// [`OrderPlan`]s with action latency (so an order can never fill the very trade it reacted to)
/// and emits [`MarketEvent::OwnFill`]s. It is the venue half of the backtest loop; `engine`'s
/// `Pipeline` is the decision half, clocked together by the harness in `app`.
///
/// Fill realism without L4 data: `queue_ahead` is estimated from the last-known L2 size at the
/// order's price (0 inside the spread). [`MakerFill`](crate::MakerFill) is already a fill-probability
/// lower bound given a queue; the estimated queue softens that guarantee, so the harness reports
/// the fill ratio for sanity (RESEARCH §3.1).
pub struct SimVenue<L> {
    resting: BTreeMap<Cloid, RestingSim>,
    depth: BTreeMap<(AssetId, i64), Qty>,
    touch: BTreeMap<AssetId, (Option<Price>, Option<Price>)>,
    kind: FillKind,
    latency: L,
    placed: u64,
}

impl<L> SimVenue<L>
where
    L: LatencyModel,
{
    /// A venue building `kind` fill models, with the given action/feed `latency`.
    pub fn new(kind: FillKind, latency: L) -> Self {
        Self {
            resting: BTreeMap::new(),
            depth: BTreeMap::new(),
            touch: BTreeMap::new(),
            kind,
            latency,
            placed: 0,
        }
    }

    /// Orders placed so far (Place + BatchModify lines) — the denominator for the fill ratio.
    pub fn placed(&self) -> u64 {
        self.placed
    }

    /// Apply this cycle's plans. New and modified orders go live at `acts_at(now)`, strictly
    /// after `now`, so they cannot match an event at `now` (the no-self-trade invariant).
    pub fn apply_plan(&mut self, plans: &BTreeMap<AssetId, OrderPlan>, now: MonoInstant) {
        let live_at = self.latency.acts_at(now);
        for plan in plans.values() {
            for action in &plan.actions {
                match action {
                    OrderAction::Place(orders) | OrderAction::BatchModify(orders) => {
                        for order in orders {
                            self.place(order, live_at);
                        }
                    }
                    OrderAction::CancelByCloid(cloids) => {
                        for cloid in cloids {
                            self.resting.remove(cloid);
                        }
                    }
                    // The OMS keys cancels by Cloid and never emits Oid cancels (no Oids exist
                    // in sim); a BatchModify reuses its Cloid, handled above as overwrite.
                    OrderAction::Cancel(_) => {
                        debug_assert!(
                            false,
                            "sim venue keys by cloid; the OMS emits no Oid cancels"
                        )
                    }
                }
            }
        }
    }

    /// Place or replace one order (BatchModify reuses the Cloid → overwrite, resetting the
    /// queue, which models a modify losing HL queue priority).
    fn place(&mut self, order: &PlaceOrder, live_at: MonoInstant) {
        let queue_ahead = self.queue_ahead(order.asset, order.side, order.exec.price());
        let fill = self.kind.build(
            order.side,
            order.exec.price(),
            queue_ahead,
            order.exec.qty(),
        );
        self.resting.insert(
            order.cloid,
            RestingSim {
                asset: order.asset,
                side: order.side,
                price: order.exec.price(),
                fill,
                live_at,
            },
        );
        self.placed += 1;
    }

    /// Resting size ahead of a new order: 0 if it improves the touch (legitimately no queue),
    /// else the last-known L2 size at its price (an estimate without L4, 0 if that level is
    /// unknown).
    fn queue_ahead(&self, asset: AssetId, side: Side, price: Price) -> Qty {
        if self.improves_touch(asset, side, price) {
            return Qty::from_mantissa(0);
        }
        self.depth
            .get(&(asset, price.mantissa()))
            .copied()
            .unwrap_or(Qty::from_mantissa(0))
    }

    /// Whether `price` is strictly better than the current touch on `side` (inside the spread).
    fn improves_touch(&self, asset: AssetId, side: Side, price: Price) -> bool {
        match self.touch.get(&asset) {
            Some((bid, ask)) => match side {
                Side::Bid => bid.is_none_or(|b| price > b),
                Side::Ask => ask.is_none_or(|a| price < a),
            },
            None => true,
        }
    }

    /// Fold one market event: refresh depth/touch from book updates, and on a trade, match the
    /// live resting orders, returning any [`MarketEvent::OwnFill`]s.
    pub fn on_event(&mut self, event: &MarketEvent, now: MonoInstant) -> Vec<MarketEvent> {
        match event {
            MarketEvent::L2Snapshot {
                asset, bids, asks, ..
            } => {
                self.reseed_depth(*asset, bids, asks);
                Vec::new()
            }
            MarketEvent::Bbo {
                asset, bid, ask, ..
            } => {
                self.refresh_touch(*asset, *bid, *ask);
                Vec::new()
            }
            MarketEvent::Trade { trade, .. } => self.match_trade(trade, now),
            _ => Vec::new(),
        }
    }

    /// Replace `asset`'s known depth from a full snapshot and set its touch to the best levels.
    fn reseed_depth(&mut self, asset: AssetId, bids: &[Level], asks: &[Level]) {
        self.depth.retain(|(a, _), _| *a != asset);
        for level in bids.iter().chain(asks) {
            self.depth
                .insert((asset, level.price().mantissa()), level.qty());
        }
        self.touch.insert(
            asset,
            (
                bids.first().map(|l| l.price()),
                asks.first().map(|l| l.price()),
            ),
        );
    }

    /// Refresh `asset`'s touch and the depth at the two touch prices from a BBO update.
    fn refresh_touch(&mut self, asset: AssetId, bid: Option<Level>, ask: Option<Level>) {
        if let Some(b) = bid {
            self.depth.insert((asset, b.price().mantissa()), b.qty());
        }
        if let Some(a) = ask {
            self.depth.insert((asset, a.price().mantissa()), a.qty());
        }
        self.touch
            .insert(asset, (bid.map(|b| b.price()), ask.map(|a| a.price())));
    }

    /// Match one public trade against the live resting orders on its instrument (those whose
    /// activation time has strictly passed), emitting an `OwnFill` per newly-filled order and
    /// dropping fully-filled orders. The fill prints at our resting price, not the trade price.
    fn match_trade(&mut self, trade: &Trade, now: MonoInstant) -> Vec<MarketEvent> {
        let mut fills = Vec::new();
        let mut filled = Vec::new();
        for (cloid, order) in self.resting.iter_mut() {
            if order.asset != trade.asset || now <= order.live_at {
                continue;
            }
            let qty = order.fill.on_trade(trade.aggressor, trade.exec);
            if qty.mantissa() > 0 {
                fills.push(MarketEvent::OwnFill {
                    asset: order.asset,
                    cloid: *cloid,
                    side: order.side,
                    price: order.price,
                    qty,
                    t_mono: now,
                });
            }
            if order.fill.is_filled() {
                filled.push(*cloid);
            }
        }
        for cloid in filled {
            self.resting.remove(&cloid);
        }
        fills
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::latency::Latency;
    use base::Exec;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    fn lvl(p: f64, s: f64) -> Level {
        Level::new(px(p), qty(s))
    }

    const BTC: AssetId = AssetId::new(0);

    fn snapshot() -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: BTC,
            bids: vec![lvl(100.0, 5.0)],
            asks: vec![lvl(101.0, 5.0)],
            t_mono: MonoInstant::new(1),
            t_wall: base::WallMs::new(1),
        }
    }

    fn place(cloid: u128, side: Side, price: f64, size: f64) -> BTreeMap<AssetId, OrderPlan> {
        let mut plans = BTreeMap::new();
        plans.insert(
            BTC,
            OrderPlan {
                actions: vec![OrderAction::Place(vec![PlaceOrder {
                    asset: BTC,
                    side,
                    exec: Exec::new(px(price), qty(size)),
                    cloid: Cloid::new(cloid),
                    reduce_only: false,
                }])],
            },
        );
        plans
    }

    fn sell(price: f64, size: f64, t: u64) -> MarketEvent {
        MarketEvent::Trade {
            trade: Trade {
                asset: BTC,
                aggressor: Side::Ask,
                exec: Exec::new(px(price), qty(size)),
            },
            t_mono: MonoInstant::new(t),
        }
    }

    #[test]
    fn an_order_cannot_fill_the_trade_it_reacted_to_even_at_zero_latency() {
        let mut venue = SimVenue::new(FillKind::Immediate, Latency::zero());
        venue.on_event(&snapshot(), MonoInstant::new(1));
        // Place at t=10 (reacting to that tick), then a trade at the SAME t=10.
        venue.apply_plan(&place(1, Side::Bid, 100.0, 1.0), MonoInstant::new(10));
        let fills = venue.on_event(&sell(100.0, 5.0, 10), MonoInstant::new(10));
        assert!(
            fills.is_empty(),
            "order live_at=10 must not match the t=10 trade"
        );
        // A later trade does fill it.
        let fills = venue.on_event(&sell(100.0, 5.0, 11), MonoInstant::new(11));
        assert_eq!(fills.len(), 1);
    }

    #[test]
    fn maker_fills_only_after_the_queue_ahead_clears() {
        let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
        venue.on_event(&snapshot(), MonoInstant::new(1)); // 5.0 resting at our bid price
        venue.apply_plan(&place(1, Side::Bid, 100.0, 2.0), MonoInstant::new(2));
        // 4.0 sells through: clears 4.0 of the 5.0 queue ahead — no fill yet.
        assert!(
            venue
                .on_event(&sell(100.0, 4.0, 3), MonoInstant::new(3))
                .is_empty()
        );
        // 3.0 more: clears the last 1.0, fills our 2.0.
        let fills = venue.on_event(&sell(100.0, 3.0, 4), MonoInstant::new(4));
        assert_eq!(fills.len(), 1);
        match &fills[0] {
            MarketEvent::OwnFill {
                cloid, qty, price, ..
            } => {
                assert_eq!(*cloid, Cloid::new(1));
                assert_eq!(*qty, qty_2());
                assert_eq!(*price, px(100.0)); // fills at our resting price
            }
            _ => panic!("expected an own fill"),
        }
    }

    fn qty_2() -> Qty {
        qty(2.0)
    }

    #[test]
    fn inside_the_spread_there_is_no_queue_ahead() {
        let mut venue = SimVenue::new(FillKind::Maker, Latency::zero());
        venue.on_event(&snapshot(), MonoInstant::new(1)); // touch 100/101
        // Bid at 100.5 improves the touch ⇒ queue_ahead 0 ⇒ first reaching trade fills.
        venue.apply_plan(&place(1, Side::Bid, 100.5, 1.0), MonoInstant::new(2));
        let fills = venue.on_event(&sell(100.5, 0.5, 3), MonoInstant::new(3));
        assert_eq!(fills.len(), 1);
    }

    #[test]
    fn batch_modify_reuses_the_cloid_and_cancel_removes() {
        let mut venue = SimVenue::new(FillKind::Immediate, Latency::zero());
        venue.on_event(&snapshot(), MonoInstant::new(1));
        venue.apply_plan(&place(1, Side::Bid, 99.0, 1.0), MonoInstant::new(2));
        // BatchModify cloid 1 to a new price 100.0.
        let mut modify = BTreeMap::new();
        modify.insert(
            BTC,
            OrderPlan {
                actions: vec![OrderAction::BatchModify(vec![PlaceOrder {
                    asset: BTC,
                    side: Side::Bid,
                    exec: Exec::new(px(100.0), qty(1.0)),
                    cloid: Cloid::new(1),
                    reduce_only: false,
                }])],
            },
        );
        venue.apply_plan(&modify, MonoInstant::new(3));
        assert_eq!(
            venue.resting.len(),
            1,
            "modify reuses the cloid, not a new order"
        );
        // A trade at the new price fills it.
        assert_eq!(
            venue
                .on_event(&sell(100.0, 1.0, 4), MonoInstant::new(4))
                .len(),
            1
        );
        // After it filled and was dropped, a cancel of a gone cloid is harmless.
        let mut cancel = BTreeMap::new();
        cancel.insert(
            BTC,
            OrderPlan {
                actions: vec![OrderAction::CancelByCloid(vec![Cloid::new(1)])],
            },
        );
        venue.apply_plan(&cancel, MonoInstant::new(5));
        assert!(venue.resting.is_empty());
    }
}
