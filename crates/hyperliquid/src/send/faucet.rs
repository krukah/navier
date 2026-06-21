//! The testnet faucet drip (HYPERLIQUID, onboarding): claim 1,000 mock USDC to an address.
//!
//! Unlike every other write, this is an **unsigned** `info` POST — `{"type":"claimDrip","user":…}` —
//! gated not by a signature but by a prior **mainnet** deposit on the same address (the anti-sybil
//! rule). Testnet only; mainnet has no faucet and the venue rejects the call there. Operator tooling,
//! never the hot path.

use venue::VenueError;

use crate::Network;

/// Claim the testnet faucet for `user` (0x-hex address): POST `{"type":"claimDrip","user":user}` to
/// `network`'s REST `/info`, returning the venue's response body verbatim (e.g. a success ack or
/// `"Drip already claimed"` / a not-yet-deposited error). No key is read — the deposit gate bounds it.
pub async fn claim_drip(network: Network, user: &str) -> Result<String, VenueError> {
    let response = reqwest::Client::new()
        .post(format!("{}/info", network.rest_url()))
        .json(&serde_json::json!({ "type": "claimDrip", "user": user }))
        .send()
        .await
        .map_err(|e| VenueError::Transport(e.to_string()))?;
    response
        .text()
        .await
        .map_err(|e| VenueError::Transport(e.to_string()))
}
