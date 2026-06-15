//! A single new resting order to place — the unit of an `OrderPlan`. SKETCH (ADR-0004).

use base::{AssetId, Cloid, Price, Qty, Side};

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
