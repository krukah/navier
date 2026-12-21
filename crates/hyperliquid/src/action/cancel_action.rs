//! The `cancel` action — cancel resting orders by venue oid.

use serde::Serialize;

use crate::Cancel;

/// A `cancel` action (HYPERLIQUID §5): `{type:"cancel", cancels:[{a,o}]}`. Many cancels ride one
/// action (1 IP request, N address requests).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CancelAction {
    #[serde(rename = "type")]
    kind: &'static str,
    cancels: Vec<Cancel>,
}

impl CancelAction {
    /// Cancel each `(asset, oid)` pair.
    pub fn new(cancels: impl IntoIterator<Item = (u32, u64)>) -> Self {
        Self {
            kind: "cancel",
            cancels: cancels.into_iter().map(|(a, o)| Cancel::new(a, o)).collect(),
        }
    }
}
