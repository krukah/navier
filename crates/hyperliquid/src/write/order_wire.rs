//! One order in HL wire shape (`{a,b,p,s,r,t,c}`) — the unit of an `order`/`batchModify` action.

use serde::Serialize;

use crate::write::Tif;

/// One order serialized to the venue's exact field set and order (HYPERLIQUID §6): asset index
/// `a`, isBuy `b`, price `p`, size `s`, reduceOnly `r`, type `t`, optional cloid `c`. Prices and
/// sizes are pre-rounded wire strings (trailing zeros stripped); the conversion from `base`
/// `Price`/`Qty` lives in the translate layer, never here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OrderWire {
    a: u32,
    b: bool,
    p: String,
    s: String,
    r: bool,
    t: OrderType,
    #[serde(skip_serializing_if = "Option::is_none")]
    c: Option<String>,
}

impl OrderWire {
    /// Assemble from already-rounded parts. `cloid` is the 0x-prefixed 128-bit hex client id,
    /// omitted from the wire when `None`.
    pub fn new(
        asset: u32,
        is_buy: bool,
        px: String,
        sz: String,
        reduce_only: bool,
        tif: Tif,
        cloid: Option<String>,
    ) -> Self {
        Self {
            a: asset,
            b: is_buy,
            p: px,
            s: sz,
            r: reduce_only,
            t: OrderType::limit(tif),
            c: cloid,
        }
    }
}

/// The `t` field — only the `{limit:{tif}}` shape navier uses (trigger orders are not quoted).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct OrderType {
    limit: Limit,
}

impl OrderType {
    fn limit(tif: Tif) -> Self {
        Self {
            limit: Limit { tif },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Limit {
    tif: Tif,
}
