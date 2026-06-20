//! How a `batchModify`/`modify` names the resting order it replaces — by venue oid or by cloid.

use serde::Serialize;

/// The resting order a modify targets (HYPERLIQUID §5). HL's modify `oid` field accepts either the
/// numeric venue oid or a navier cloid (its 0x-hex). The OMS works in cloid-space before
/// reconciliation, so live requotes target by [`ModifyTarget::Cloid`]; reconcile-time corrections
/// may target a known oid. Serializes **untagged** — a bare integer for an oid, a string for a
/// cloid — exactly as the SDK encodes the two cases.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ModifyTarget {
    /// The venue order id.
    Oid(u64),
    /// The navier client order id (0x-prefixed 128-bit hex).
    Cloid(String),
}
