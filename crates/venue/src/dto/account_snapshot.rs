//! Authoritative account state for reconciliation on (re)connect. A sketch.

use base::{AssetId, Cloid};

/// Authoritative account state used for reconciliation on (re)connect — the
/// `clearinghouseState` / `openOrders` analog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountSnapshot {
    resting: Vec<(Cloid, AssetId)>,
}

impl AccountSnapshot {
    /// A snapshot of the orders the venue believes are live.
    #[must_use]
    pub fn new(resting: Vec<(Cloid, AssetId)>) -> Self {
        Self { resting }
    }

    /// Resting orders the venue believes are live, by client order id.
    #[must_use]
    pub fn resting(&self) -> &[(Cloid, AssetId)] {
        &self.resting
    }
}
