//! One-shot cancel of resting orders by `(asset, oid)` — clean-book tooling for the live trader's
//! startup clear and graceful cancel-on-exit. Signed by the agent and submitted over REST
//! `/exchange`, off the live WS `post` path, so it stands alone from the running [`ActionSender`].

use venue::VenueError;

use crate::AgentWallet;
use crate::CancelAction;
use crate::ExchangeRequest;
use crate::L1Action;
use crate::Network;

/// Sign one `cancel` action covering every `(asset_index, oid)` and submit it over REST
/// `/exchange`, returning the venue response. Used to clear the book on startup and on graceful
/// shutdown so a killed process never leaves orphaned resting orders. `nonce` is a fresh wall-ms
/// (the live `Execution` has stopped by shutdown, so there is no nonce race).
pub async fn cancel_orders(
    wallet: &AgentWallet,
    network: Network,
    cancels: &[(u32, u64)],
    nonce: u64,
) -> Result<String, VenueError> {
    let action = L1Action::Cancel(CancelAction::new(cancels.iter().copied()));
    let request = ExchangeRequest::sign(wallet, action, nonce, None, None, Vec::new())
        .map_err(|e| VenueError::Rejected(e.to_string()))?;
    let response = reqwest::Client::new()
        .post(format!("{}/exchange", network.rest_url()))
        .json(&request)
        .send()
        .await
        .map_err(|e| VenueError::Transport(e.to_string()))?;
    response
        .text()
        .await
        .map_err(|e| VenueError::Transport(e.to_string()))
}
