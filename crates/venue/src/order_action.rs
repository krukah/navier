//! One primitive venue action composed into an `OrderPlan`. SKETCH (ADR-0004).

use base::{Cloid, Oid};

use crate::place_order::PlaceOrder;

/// One primitive venue action. The OMS composes these into an `OrderPlan`; HL maps
/// them to wire actions (`batchModify` is the primary requote primitive, IP weight
/// `1 + floor(n/40)` — see `docs/OMS.md`, `docs/venue/HYPERLIQUID.md`).
#[derive(Clone, Debug, PartialEq)]
pub enum OrderAction {
    /// Place new resting orders.
    Place(Vec<PlaceOrder>),
    /// Cancel resting orders by venue order id.
    Cancel(Vec<Oid>),
    /// Cancel resting orders by client order id.
    CancelByCloid(Vec<Cloid>),
    /// Atomic cancel-and-replace of resting orders (the primary requote primitive).
    BatchModify(Vec<PlaceOrder>),
}
