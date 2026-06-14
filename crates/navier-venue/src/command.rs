//! Normalized outbound commands — the `OrderPlan` the OMS emits on the egress ring.
//!
//! The engine does **not** serialize or sign these; `navier-hyperliquid` does, on the
//! control plane, after draining the egress ring (ARCHITECTURE "What crosses the
//! rings"). SKETCH (ADR-0004).

use navier_core::{AssetId, Cloid, Oid, Price, Qty, Side};

/// A single new resting order to place. Quoted post-only (`Alo`) by construction; the
/// `maker_only` invariant lives upstream in the intent/target-book (CLAUDE.md §5.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceOrder {
    /// Instrument.
    pub asset: AssetId,
    /// Side.
    pub side: Side,
    /// Limit price.
    pub price: Price,
    /// Size.
    pub qty: Qty,
    /// Client order id assigned by the OMS.
    pub cloid: Cloid,
    /// Whether the order may only reduce the current position.
    pub reduce_only: bool,
}

/// One primitive venue action. The OMS composes these into an [`OrderPlan`]; HL maps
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

/// The minimal set of venue primitives to move the venue's resting orders to the
/// target book. Produced by the OMS, consumed by the venue implementation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OrderPlan {
    /// The ordered actions to apply this cycle.
    pub actions: Vec<OrderAction>,
}

impl OrderPlan {
    /// An empty plan (nothing to do this cycle).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Whether the plan has no actions.
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}
