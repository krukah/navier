use std::collections::BTreeMap;

use base::{AssetId, Cloid, Exec, Instrument, Level, MonoInstant, Pxx, Qty, Side, SignedQty, Universe, WallMs};
use venue::{MarketEvent, OrderAction, OrderPlan, PlaceOrder, Trade};

use crate::{FeatureRow, MarginModel};

/// Builders for the unit tests' prices, sizes, events, and plans, written in whole units.
pub(super) struct Fx;

impl Fx {
    pub(super) const BTC: AssetId = AssetId::new(0);

    #[allow(clippy::cast_possible_truncation)] // test literals in whole units sit well inside i64
    fn mantissa(units: f64) -> i64 {
        (units * 1e8).round() as i64
    }

    pub(super) fn px(units: f64) -> Pxx {
        Pxx::from_mantissa(Self::mantissa(units))
    }

    pub(super) fn qty(units: f64) -> Qty {
        Qty::from_mantissa(Self::mantissa(units))
    }

    pub(super) fn signed(side: Side, units: f64) -> SignedQty {
        SignedQty::new(side, Self::qty(units))
    }

    pub(super) fn lvl(price: f64, size: f64) -> Level {
        Level::new(Self::px(price), Self::qty(size))
    }

    pub(super) fn exec(price: f64, size: f64) -> Exec {
        Exec::new(Self::px(price), Self::qty(size))
    }

    /// A BTC margin model at 50x max leverage.
    pub(super) fn margin() -> MarginModel {
        MarginModel::new(&Universe::new(vec![
            Instrument::builder(Self::BTC, "BTC")
                .sz_decimals(5)
                .max_leverage(50)
                .build(),
        ]))
    }

    /// A BTC book of 5.0 @ 100 / 5.0 @ 101 at t=1.
    pub(super) fn snapshot() -> MarketEvent {
        MarketEvent::L2Snapshot {
            asset: Self::BTC,
            bids: vec![Self::lvl(100.0, 5.0)],
            asks: vec![Self::lvl(101.0, 5.0)],
            t_mono: MonoInstant::new(1),
            t_wall: WallMs::new(1),
        }
    }

    fn order(cloid: u128, side: Side, price: f64, size: f64) -> PlaceOrder {
        PlaceOrder {
            asset: Self::BTC,
            side,
            exec: Self::exec(price, size),
            cloid: Cloid::new(cloid),
            reduce_only: false,
        }
    }

    fn plan(action: OrderAction) -> BTreeMap<AssetId, OrderPlan> {
        BTreeMap::from([(Self::BTC, OrderPlan { actions: vec![action] })])
    }

    pub(super) fn place(cloid: u128, side: Side, price: f64, size: f64) -> BTreeMap<AssetId, OrderPlan> {
        Self::plan(OrderAction::Place(vec![Self::order(cloid, side, price, size)]))
    }

    pub(super) fn modify(cloid: u128, side: Side, price: f64, size: f64) -> BTreeMap<AssetId, OrderPlan> {
        Self::plan(OrderAction::BatchModify(vec![Self::order(cloid, side, price, size)]))
    }

    pub(super) fn cancel(cloid: u128) -> BTreeMap<AssetId, OrderPlan> {
        Self::plan(OrderAction::CancelByCloid(vec![Cloid::new(cloid)]))
    }

    /// A public sell-aggressor BTC trade at `t`.
    pub(super) fn sell(price: f64, size: f64, t: u64) -> MarketEvent {
        MarketEvent::Trade {
            trade: Trade {
                asset: Self::BTC,
                aggressor: Side::Ask,
                exec: Self::exec(price, size),
            },
            t_mono: MonoInstant::new(t),
        }
    }

    /// An equity series from `(nanos, equity)` pairs.
    pub(super) fn series(points: &[(u64, f64)]) -> Vec<(MonoInstant, f64)> {
        points.iter().map(|&(t, e)| (MonoInstant::new(t), e)).collect()
    }

    /// A fully populated feature row, varying the best bid mantissa and microprice.
    pub(super) fn row(best_bid: i64, microprice: f64) -> FeatureRow {
        FeatureRow::new(
            MonoInstant::new(1),
            AssetId::new(0),
            Some(Pxx::from_mantissa(best_bid)),
            Some(Pxx::from_mantissa(101)),
            Some(100.5),
            Some(1.0),
            Some(0.6),
            Some(microprice),
            Some(0.58),
            4.0,
            -1.0,
            Some(0.4),
            [Some(1.2), None, None],
            Some(Pxx::from_mantissa(100)),
            Some(Pxx::from_mantissa(101)),
        )
    }
}
