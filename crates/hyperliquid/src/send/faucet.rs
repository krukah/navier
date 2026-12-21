//! The testnet faucet drip: claim 1,000 mock USDC to an address. Unlike every other write this is
//! an **unsigned** `info` POST, gated by a prior mainnet deposit on the same address (anti-sybil).
//! Testnet only; mainnet has no faucet and rejects the call.

use venue::VenueError;

use crate::Info;

impl Info {
    /// Claim the testnet faucet for `user` (0x-hex address), returning the venue's response body
    /// verbatim (a success ack, `"Drip already claimed"`, or a not-yet-deposited error).
    pub async fn claim_drip(&self, user: &str) -> Result<String, VenueError> {
        self.query(&serde_json::json!({ "type": "claimDrip", "user": user }))
            .await
            .map_err(|e| VenueError::Transport(e.to_string()))
    }
}
