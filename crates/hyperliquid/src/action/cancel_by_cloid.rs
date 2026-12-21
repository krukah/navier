//! One `cancelByCloid` entry: asset index and 0x-hex cloid.

use serde::Serialize;

/// `{asset, cloid}` — field order is the msgpack preimage order; do not reorder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct CancelByCloid {
    asset: u32,
    cloid: String,
}

impl CancelByCloid {
    pub(crate) fn new(asset: u32, cloid: String) -> Self {
        Self { asset, cloid }
    }
}
