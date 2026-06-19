//! One believed resting order (OMS §2–3).

use base::*;

/// One order the OMS believes is resting on the venue, named by its engine-chosen
/// [`Cloid`](base::Cloid) (OMS §3) — the stable identity that survives reconnects and matches
/// acks/fills without the `oid` race. Believed state is a cache; the venue is authoritative
/// (OMS §6). The `oid` and the full `OrderState` machine (`PendingNew`/`Resting`/… §2) arrive
/// with reconciliation; this is the minimal record the diff matches against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestingOrder {
    cloid: Cloid,
    asset: AssetId,
    side: Side,
    exec: Exec,
}

impl RestingOrder {
    /// A believed resting order for `cloid` on `asset`/`side` at `exec`.
    pub fn new(cloid: Cloid, asset: AssetId, side: Side, exec: Exec) -> Self {
        Self {
            cloid,
            asset,
            side,
            exec,
        }
    }

    /// The client order id (its stable identity).
    pub fn cloid(self) -> Cloid {
        self.cloid
    }

    /// The instrument.
    pub fn asset(self) -> AssetId {
        self.asset
    }

    /// The side.
    pub fn side(self) -> Side {
        self.side
    }

    /// The resting price and size.
    pub fn exec(self) -> Exec {
        self.exec
    }
}
