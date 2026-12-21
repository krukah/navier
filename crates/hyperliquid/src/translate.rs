//! Translate a venue `OrderPlan` into the HL `L1Action`s that realize it (HYPERLIQUID §5).

use base::{AssetId, Cloid};
use venue::{OrderAction as VenueAction, OrderPlan, PlaceOrder};

use crate::BatchModifyAction;
use crate::CancelAction;
use crate::CancelByCloidAction;
use crate::L1Action;
use crate::ModifyTarget;
use crate::OrderAction;
use crate::OrderWire;
use crate::Tif;

impl L1Action {
    /// Map one instrument's [`OrderPlan`] into the L1 actions that realize it, one per venue action
    /// in plan order; coalescing across instruments is the action sender's job. Quotes go out `Alo`,
    /// and requotes target the resting order **by cloid** (the OMS works in cloid-space).
    #[must_use]
    pub fn translate(asset: AssetId, plan: &OrderPlan) -> Vec<Self> {
        plan.actions()
            .iter()
            .map(|action| Self::from_venue(asset, action))
            .collect()
    }

    fn from_venue(asset: AssetId, action: &VenueAction) -> Self {
        match action {
            VenueAction::Place(orders) => {
                Self::Order(OrderAction::new(orders.iter().map(|o| OrderWire::alo(asset, o)).collect()))
            }
            VenueAction::Cancel(oids) => Self::Cancel(CancelAction::new(oids.iter().map(|o| (asset.index(), o.get())))),
            VenueAction::CancelByCloid(cloids) => Self::CancelByCloid(CancelByCloidAction::new(
                cloids.iter().map(|c| (asset.index(), OrderWire::cloid_hex(*c))),
            )),
            VenueAction::BatchModify(orders) => Self::BatchModify(BatchModifyAction::new(
                orders
                    .iter()
                    .map(|o| (ModifyTarget::Cloid(OrderWire::cloid_hex(o.cloid())), OrderWire::alo(asset, o))),
            )),
        }
    }
}

impl OrderWire {
    /// One `PlaceOrder` → an `Alo` order wire for `asset`, carrying its cloid.
    fn alo(asset: AssetId, order: &PlaceOrder) -> Self {
        Self::new(
            asset.index(),
            order.side().is_buy(),
            Self::decimal(Self::round_px(order.exec().price().mantissa(), order.side().is_buy())),
            Self::decimal(order.exec().qty().mantissa()),
            order.reduce_only(),
            Tif::Alo,
            Some(Self::cloid_hex(order.cloid())),
        )
    }

    /// A cloid as the venue's `0x`-prefixed, zero-padded 128-bit hex (`Cloid::to_raw` shape).
    pub(crate) fn cloid_hex(cloid: Cloid) -> String {
        format!("0x{:032x}", cloid.get())
    }
}
