//! One-shot cancel of resting orders by `(asset, oid)` — clean-book tooling for the live trader's
//! startup clear and graceful cancel-on-exit. Submitted over REST `/exchange`, off the live WS
//! `post` path, so it stands alone from the running [`ActionSender`](crate::ActionSender).

use venue::VenueError;

use crate::AgentWallet;
use crate::CancelAction;
use crate::ExchangeRequest;
use crate::L1Action;

impl AgentWallet {
    /// Sign one `cancel` covering every `(asset_index, oid)` and submit it, returning the venue
    /// response. Runs on startup and graceful shutdown so a killed process never orphans resting
    /// orders; `nonce` is a fresh wall-ms (no live `Execution` races it then).
    pub async fn cancel_orders(&self, cancels: &[(u32, u64)], nonce: u64) -> Result<String, VenueError> {
        let action = L1Action::Cancel(CancelAction::new(cancels.iter().copied()));
        ExchangeRequest::sign(self, action, nonce, None, None, Vec::new())
            .map_err(|e| VenueError::Rejected(e.to_string()))?
            .submit(self.network())
            .await
    }
}
