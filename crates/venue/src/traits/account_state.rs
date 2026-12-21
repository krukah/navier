//! Authoritative account-state trait, queried on (re)connect. A sketch.

use crate::dto::AccountSnapshot;

/// Authoritative position/margin/open-order state, queried for reconciliation on every
/// (re)connect.
pub trait AccountState {
    /// Take an authoritative snapshot of account state.
    fn snapshot(&self) -> AccountSnapshot;
}
