//! One `batchModify` entry: the target resting order and its replacement.

use serde::Serialize;

use crate::ModifyTarget;
use crate::OrderWire;

/// `{oid, order}` — field order is the msgpack preimage order; do not reorder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Modify {
    oid: ModifyTarget,
    order: OrderWire,
}

impl Modify {
    pub(crate) fn new(oid: ModifyTarget, order: OrderWire) -> Self {
        Self { oid, order }
    }
}
