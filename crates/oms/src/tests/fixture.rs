use base::*;
use venue::{OrderAction, OrderPlan};

use crate::Oms;

/// Builders for test books and counters over emitted plans.
pub(crate) struct Fixture;

impl Fixture {
    pub(crate) const BTC: AssetId = AssetId::new(0);

    /// A price from a literal, parsed exactly.
    pub(crate) fn px(v: f64) -> Pxx {
        Pxx::from_decimal_str(&v.to_string()).unwrap()
    }

    /// A size from a literal, parsed exactly.
    pub(crate) fn qty(v: f64) -> Qty {
        Qty::from_decimal_str(&v.to_string()).unwrap()
    }

    /// A non-reduce-only target level.
    pub(crate) fn level(price: f64, size: f64) -> TargetLevel {
        TargetLevel::new(Self::px(price), Self::qty(size), false)
    }

    /// A target book from best-first levels.
    pub(crate) fn book(bids: Vec<TargetLevel>, asks: Vec<TargetLevel>) -> TargetBook {
        TargetBook::new(bids, asks)
    }

    /// An OMS with a tight band: 0.01 price, 0.001 size.
    pub(crate) fn oms() -> Oms {
        Oms::new(Self::px(0.01), Self::qty(0.001))
    }

    /// Orders across the plan's actions that `which` counts.
    pub(crate) fn count(plan: &OrderPlan, which: fn(&OrderAction) -> Option<usize>) -> usize {
        plan.actions().iter().filter_map(which).sum()
    }

    /// Orders in a `Place` action.
    pub(crate) fn places(a: &OrderAction) -> Option<usize> {
        match a {
            OrderAction::Place(v) => Some(v.len()),
            _ => None,
        }
    }

    /// Orders in a `BatchModify` action.
    pub(crate) fn modifies(a: &OrderAction) -> Option<usize> {
        match a {
            OrderAction::BatchModify(v) => Some(v.len()),
            _ => None,
        }
    }

    /// Cloids in a `CancelByCloid` action.
    pub(crate) fn cancels(a: &OrderAction) -> Option<usize> {
        match a {
            OrderAction::CancelByCloid(v) => Some(v.len()),
            _ => None,
        }
    }
}
