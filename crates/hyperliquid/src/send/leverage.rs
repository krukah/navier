//! One-shot `updateLeverage` — set an asset's leverage / margin mode at startup. Signed by the
//! agent and submitted over REST `/exchange`, off the live WS `post` path, so it stands alone from
//! the running [`ActionSender`] (the same standalone pattern as [`cancel_orders`](crate::cancel_orders)).

use venue::VenueError;

use crate::AgentWallet;
use crate::ExchangeRequest;
use crate::L1Action;
use crate::Network;
use crate::UpdateLeverageAction;

/// Sign one `updateLeverage` action for `asset` and submit it over REST `/exchange`, returning the
/// venue response. `leverage` must be within the asset's venue `maxLeverage` (the caller clamps);
/// `is_cross` selects cross (shared collateral) vs isolated margin. Sent once at startup before
/// quoting begins, so there is no live nonce race — `nonce` is a fresh wall-ms.
pub async fn update_leverage(
    wallet: &AgentWallet,
    network: Network,
    asset: u32,
    is_cross: bool,
    leverage: u32,
    nonce: u64,
) -> Result<String, VenueError> {
    let action = L1Action::UpdateLeverage(UpdateLeverageAction::new(asset, is_cross, leverage));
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
