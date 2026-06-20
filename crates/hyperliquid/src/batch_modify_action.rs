//! The `batchModify` action — the primary requote primitive (atomic cancel-replace of N orders).

use serde::Serialize;

use crate::order_wire::OrderWire;

/// A `batchModify` action (HYPERLIQUID §5, §7): `{type:"batchModify", modifies:[{oid, order}]}`.
/// One signed action moves N resting orders at IP weight `1 + floor(n/40)` — the reason a full
/// ladder requote costs near-constant weight.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BatchModifyAction {
    #[serde(rename = "type")]
    kind: &'static str,
    modifies: Vec<Modify>,
}

impl BatchModifyAction {
    /// Replace each resting `oid` with the paired new [`OrderWire`].
    pub fn new(modifies: impl IntoIterator<Item = (u64, OrderWire)>) -> Self {
        Self {
            kind: "batchModify",
            modifies: modifies
                .into_iter()
                .map(|(oid, order)| Modify { oid, order })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Modify {
    oid: u64,
    order: OrderWire,
}
