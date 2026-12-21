//! One-shot `updateLeverage` — set an asset's leverage / margin mode at startup, over REST
//! `/exchange` like [`AgentWallet::cancel_orders`].

use venue::VenueError;

use crate::AgentWallet;
use crate::ExchangeRequest;
use crate::L1Action;
use crate::UpdateLeverageAction;

impl AgentWallet {
    /// Sign one `updateLeverage` for `asset` and submit it, returning the venue response.
    /// `leverage` must be within the asset's `maxLeverage` (the caller clamps); `is_cross` selects
    /// cross vs isolated margin. Sent once before quoting, so `nonce` is a fresh wall-ms.
    pub async fn update_leverage(
        &self,
        asset: u32,
        is_cross: bool,
        leverage: u32,
        nonce: u64,
    ) -> Result<String, VenueError> {
        let action = L1Action::UpdateLeverage(UpdateLeverageAction::new(asset, is_cross, leverage));
        ExchangeRequest::sign(self, action, nonce, None, None, Vec::new())
            .map_err(|e| VenueError::Rejected(e.to_string()))?
            .submit(self.network())
            .await
    }
}
