//! One `cancel` entry: asset index and venue oid.

use serde::Serialize;

/// `{a, o}` — field order is the msgpack preimage order; do not reorder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Cancel {
    a: u32,
    o: u64,
}

impl Cancel {
    pub(crate) fn new(a: u32, o: u64) -> Self {
        Self { a, o }
    }
}
