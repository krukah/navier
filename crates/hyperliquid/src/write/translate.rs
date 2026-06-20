//! Translate a venue `OrderPlan` into the HL `L1Action`s that realize it (HYPERLIQUID §5).

use base::{AssetId, Cloid};
use venue::{OrderAction as VenueAction, OrderPlan, PlaceOrder};

use crate::write::BatchModifyAction;
use crate::write::CancelAction;
use crate::write::CancelByCloidAction;
use crate::write::L1Action;
use crate::write::ModifyTarget;
use crate::write::OrderAction;
use crate::write::OrderWire;
use crate::write::Tif;
use crate::write::wire_decimal;

/// Map one instrument's [`OrderPlan`] into the HL [`L1Action`]s that realize it. The plan is
/// already per-asset and grouped (cancels, then requotes, then places — OMS §4), so each venue
/// action becomes exactly one signed L1 action; coalescing across instruments into the fewest
/// signed sends is the action sender's job (WP-5). Quotes go out `Alo` (post-only, CLAUDE §5.4);
/// requotes target the resting order **by cloid**, since the OMS works in cloid-space until
/// reconciliation maps cloids to oids.
pub fn translate(asset: AssetId, plan: &OrderPlan) -> Vec<L1Action> {
    plan.actions
        .iter()
        .map(|action| one(asset, action))
        .collect()
}

fn one(asset: AssetId, action: &VenueAction) -> L1Action {
    match action {
        VenueAction::Place(orders) => L1Action::Order(OrderAction::new(
            orders.iter().map(|o| wire(asset, o)).collect(),
        )),
        VenueAction::Cancel(oids) => L1Action::Cancel(CancelAction::new(
            oids.iter().map(|o| (asset.index(), o.get())),
        )),
        VenueAction::CancelByCloid(cloids) => L1Action::CancelByCloid(CancelByCloidAction::new(
            cloids.iter().map(|c| (asset.index(), cloid_hex(*c))),
        )),
        VenueAction::BatchModify(orders) => L1Action::BatchModify(BatchModifyAction::new(
            orders
                .iter()
                .map(|o| (ModifyTarget::Cloid(cloid_hex(o.cloid)), wire(asset, o))),
        )),
    }
}

/// One `PlaceOrder` → an `Alo` order wire for `asset`, carrying its cloid.
fn wire(asset: AssetId, order: &PlaceOrder) -> OrderWire {
    OrderWire::new(
        asset.index(),
        order.side.is_buy(),
        wire_decimal(order.exec.price().mantissa()),
        wire_decimal(order.exec.qty().mantissa()),
        order.reduce_only,
        Tif::Alo,
        Some(cloid_hex(order.cloid)),
    )
}

/// A cloid as the venue's `0x`-prefixed, zero-padded 128-bit hex (`Cloid::to_raw` shape).
fn cloid_hex(cloid: Cloid) -> String {
    format!("0x{:032x}", cloid.get())
}
