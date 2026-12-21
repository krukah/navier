use std::collections::BTreeMap;

use base::{AssetId, Cloid, Level, MonoInstant, Pxx, Qty, Side};
use venue::{MarketEvent, OrderAction, OrderPlan, PlaceOrder, Trade};

use super::resting_sim::RestingSim;
use crate::FillKind;
use crate::model::LatencyModel;

/// An in-memory venue matching our resting orders against the replayed trade tape: the venue
/// half of the backtest loop. Applies [`OrderPlan`]s with action latency (an order never fills
/// the trade it reacted to) and emits [`MarketEvent::OwnFill`]s. Without L4 data, `queue_ahead`
/// is the last-known L2 size at the order's price (0 inside the spread); that estimate softens
/// [`MakerFill`](crate::MakerFill)'s lower bound, so the harness reports the fill ratio.
pub struct SimVenue<L> {
    resting: BTreeMap<Cloid, RestingSim>,
    depth: BTreeMap<(AssetId, i64), Qty>,
    touch: BTreeMap<AssetId, (Option<Pxx>, Option<Pxx>)>,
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

    /// Orders placed so far (Place + `BatchModify` lines) — the denominator for the fill ratio.
    pub fn placed(&self) -> u64 {
        self.placed
    }

    fn placed_mut(&mut self) -> &mut u64 {
        &mut self.placed
    }

    /// Our resting orders currently on the book.
    pub fn open_orders(&self) -> usize {
        self.resting.len()
    }

    /// Apply this cycle's plans. New and modified orders go live at `acts_at(now)`, strictly
    /// after `now`, so they cannot match an event at `now` (the no-self-trade invariant). The OMS
    /// keys cancels by Cloid and never emits Oid cancels (no Oids exist in sim).
    pub fn apply_plan(&mut self, plans: &BTreeMap<AssetId, OrderPlan>, now: MonoInstant) {
        let live_at = self.latency().acts_at(now);
        for plan in plans.values() {
            for action in plan.actions() {
                match action {
                    OrderAction::Place(orders) | OrderAction::BatchModify(orders) => {
                        for order in orders {
                            self.place(order, live_at);
                        }
                    }
                    OrderAction::CancelByCloid(cloids) => {
                        for cloid in cloids {
                            self.resting_mut().remove(cloid);
                        }
                    }
                    OrderAction::Cancel(_) => {
                        debug_assert!(false, "sim venue keys by cloid; the OMS emits no Oid cancels");
                    }
                }
            }
        }
    }

    /// Place or replace one order (`BatchModify` reuses the Cloid → overwrite, resetting the
    /// queue, which models a modify losing HL queue priority).
    fn place(&mut self, order: &PlaceOrder, live_at: MonoInstant) {
        let queue_ahead = self.queue_ahead(order.asset(), order.side(), order.exec().price());
        let fill = self
            .kind()
            .build(order.side(), order.exec().price(), queue_ahead, order.exec().qty());
        self.resting_mut()
            .insert(order.cloid(), RestingSim::new(order.asset(), order.side(), order.exec().price(), fill, live_at));
        *self.placed_mut() += 1;
    }

    /// Resting size ahead of a new order: 0 if it improves the touch (legitimately no queue),
    /// else the last-known L2 size at its price (an estimate without L4, 0 if that level is
    /// unknown).
    fn queue_ahead(&self, asset: AssetId, side: Side, price: Pxx) -> Qty {
        if self.improves_touch(asset, side, price) {
            return Qty::from_mantissa(0);
        }
        self.depth()
            .get(&(asset, price.mantissa()))
            .copied()
            .unwrap_or(Qty::from_mantissa(0))
    }

    /// Whether `price` is strictly better than the current touch on `side` (inside the spread).
    fn improves_touch(&self, asset: AssetId, side: Side, price: Pxx) -> bool {
        match self.touch().get(&asset) {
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
            MarketEvent::L2Snapshot { asset, bids, asks, .. } => {
                self.reseed_depth(*asset, bids, asks);
                Vec::new()
            }
            MarketEvent::Bbo { asset, bid, ask, .. } => {
                self.refresh_touch(*asset, *bid, *ask);
                Vec::new()
            }
            MarketEvent::Trade { trade, .. } => self.match_trade(trade, now),
            _ => Vec::new(),
        }
    }

    /// Replace `asset`'s known depth from a full snapshot and set its touch to the best levels.
    fn reseed_depth(&mut self, asset: AssetId, bids: &[Level], asks: &[Level]) {
        self.depth_mut().retain(|(a, _), _| *a != asset);
        for level in bids.iter().chain(asks) {
            self.depth_mut().insert((asset, level.price().mantissa()), level.qty());
        }
        self.touch_mut()
            .insert(asset, (bids.first().copied().map(Level::price), asks.first().copied().map(Level::price)));
    }

    /// Refresh `asset`'s touch and the depth at the two touch prices from a BBO update.
    fn refresh_touch(&mut self, asset: AssetId, bid: Option<Level>, ask: Option<Level>) {
        if let Some(b) = bid {
            self.depth_mut().insert((asset, b.price().mantissa()), b.qty());
        }
        if let Some(a) = ask {
            self.depth_mut().insert((asset, a.price().mantissa()), a.qty());
        }
        self.touch_mut()
            .insert(asset, (bid.map(base::Level::price), ask.map(base::Level::price)));
    }

    /// Match one public trade against the live resting orders on its instrument (those whose
    /// activation time has strictly passed), emitting an `OwnFill` per newly-filled order and
    /// dropping fully-filled orders. The fill prints at our resting price, not the trade price.
    fn match_trade(&mut self, trade: &Trade, now: MonoInstant) -> Vec<MarketEvent> {
        let mut fills = Vec::new();
        let mut filled = Vec::new();
        for (cloid, order) in self.resting_mut() {
            if !order.is_live_for(trade, now) {
                continue;
            }
            fills.extend(order.on_trade(*cloid, trade, now));
            if order.is_filled() {
                filled.push(*cloid);
            }
        }
        for cloid in filled {
            self.resting_mut().remove(&cloid);
        }
        fills
    }

    const fn depth(&self) -> &BTreeMap<(AssetId, i64), Qty> {
        &self.depth
    }

    fn depth_mut(&mut self) -> &mut BTreeMap<(AssetId, i64), Qty> {
        &mut self.depth
    }

    const fn kind(&self) -> FillKind {
        self.kind
    }

    const fn latency(&self) -> &L {
        &self.latency
    }

    fn resting_mut(&mut self) -> &mut BTreeMap<Cloid, RestingSim> {
        &mut self.resting
    }

    const fn touch(&self) -> &BTreeMap<AssetId, (Option<Pxx>, Option<Pxx>)> {
        &self.touch
    }

    fn touch_mut(&mut self) -> &mut BTreeMap<AssetId, (Option<Pxx>, Option<Pxx>)> {
        &mut self.touch
    }
}
