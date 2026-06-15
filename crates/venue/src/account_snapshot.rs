//! Authoritative account state for reconciliation on (re)connect. SKETCH (ADR-0004).

use base::{AssetId, Cloid};

/// Authoritative account state used for reconciliation on (re)connect — the
/// `clearinghouseState` / `openOrders` analog (SKETCH).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountSnapshot {
    /// Resting orders the venue believes are live, by client order id.
    pub resting: Vec<(Cloid, AssetId)>,
}
