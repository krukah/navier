//! The catalog of L1 (phantom-agent-signed) actions navier emits.

use serde::Serialize;

use crate::BatchModifyAction;
use crate::CancelAction;
use crate::CancelByCloidAction;
use crate::OrderAction;
use crate::ScheduleCancelAction;
use crate::UpdateIsolatedMarginAction;
use crate::UpdateLeverageAction;

/// One L1 action, signed via the phantom-agent scheme (HYPERLIQUID §4.1, §5). Serializes
/// **untagged** — exactly as the inner action's wire map — so the msgpack hashing preimage is the
/// action itself (each variant already carries its `type` field). The translate layer (WP-4)
/// produces these from `venue::OrderPlan`; the action sender (WP-5) signs and emits them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum L1Action {
    /// Initial placement.
    Order(OrderAction),
    /// Cancel by oid.
    Cancel(CancelAction),
    /// Cancel by cloid.
    CancelByCloid(CancelByCloidAction),
    /// Atomic cancel-replace requote.
    BatchModify(BatchModifyAction),
    /// Dead-man's switch.
    ScheduleCancel(ScheduleCancelAction),
    /// Set an asset's leverage / margin mode.
    UpdateLeverage(UpdateLeverageAction),
    /// Add/remove margin on an isolated position.
    UpdateIsolatedMargin(UpdateIsolatedMarginAction),
}
