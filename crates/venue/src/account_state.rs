//! Authoritative account-state trait, queried on (re)connect. SKETCH (ADR-0004).

use crate::account_snapshot::AccountSnapshot;

/// Authoritative position/margin/open-order state, queried for reconciliation on every
/// (re)connect.
pub trait AccountState {
    /// Take an authoritative snapshot of account state.
    fn snapshot(&self) -> AccountSnapshot;
}
