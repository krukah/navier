//! A single new resting order to place — the unit of an `OrderPlan`. A sketch.

use base::{AssetId, Cloid, Exec, Side};

/// A single new resting order to place. Quoted post-only (`Alo`) by construction; the
/// `maker_only` invariant lives upstream in the intent/target-book.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceOrder {
    asset: AssetId,
    side: Side,
    exec: Exec,
    cloid: Cloid,
    reduce_only: bool,
}

impl PlaceOrder {
    /// An order on `asset`/`side` at `exec`, named by the OMS-assigned `cloid`.
    #[must_use]
    pub fn new(asset: AssetId, side: Side, exec: Exec, cloid: Cloid, reduce_only: bool) -> Self {
        Self {
            asset,
            side,
            exec,
            cloid,
            reduce_only,
        }
    }

    /// Instrument.
    #[must_use]
    pub fn asset(&self) -> AssetId {
        self.asset
    }

    /// Side.
    #[must_use]
    pub fn side(&self) -> Side {
        self.side
    }

    /// Limit price and size.
    #[must_use]
    pub fn exec(&self) -> Exec {
        self.exec
    }

    /// Client order id assigned by the OMS.
    #[must_use]
    pub fn cloid(&self) -> Cloid {
        self.cloid
    }

    /// Whether the order may only reduce the current position.
    #[must_use]
    pub fn reduce_only(&self) -> bool {
        self.reduce_only
    }
}
