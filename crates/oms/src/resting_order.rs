//! One believed resting order.

use base::*;

/// One order the OMS believes is resting, named by its engine-chosen [`Cloid`](base::Cloid): the
/// identity that survives reconnects and matches acks/fills without the `oid` race. Belief is a
/// cache; the venue is authoritative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestingOrder {
    cloid: Cloid,
    asset: AssetId,
    side: Side,
    exec: Exec,
}

impl RestingOrder {
    /// A believed resting order for `cloid` on `asset`/`side` at `exec`.
    #[must_use]
    pub fn new(cloid: Cloid, asset: AssetId, side: Side, exec: Exec) -> Self {
        Self {
            cloid,
            asset,
            side,
            exec,
        }
    }

    /// The client order id (its stable identity).
    #[must_use]
    pub fn cloid(self) -> Cloid {
        self.cloid
    }

    /// The instrument.
    #[must_use]
    pub fn asset(self) -> AssetId {
        self.asset
    }

    /// The side.
    #[must_use]
    pub fn side(self) -> Side {
        self.side
    }

    /// The resting price and size.
    #[must_use]
    pub fn exec(self) -> Exec {
        self.exec
    }

    /// Apply a fill of `qty` against this order's remaining resting size. Returns the
    /// order with its size reduced, or `None` once fully (or over-) filled.
    #[must_use]
    pub fn fill(self, qty: Qty) -> Option<Self> {
        let remaining = self.exec().qty().mantissa() - qty.mantissa();
        (remaining > 0).then(|| {
            Self::new(
                self.cloid(),
                self.asset(),
                self.side(),
                Exec::new(self.exec().price(), Qty::from_mantissa(remaining)),
            )
        })
    }
}
