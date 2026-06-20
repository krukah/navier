//! The signed `/exchange` request body (HYPERLIQUID §5).

use alloy_primitives::Address;
use serde::Serialize;

use crate::agent_wallet::AgentWallet;
use crate::l1_action::L1Action;
use crate::sign_error::SignError;
use crate::signature::Signature;

/// A signed exchange action ready for the wire (HYPERLIQUID §5): the action, its nonce, the
/// `{r,s,v}` signature, and the optional `vaultAddress`/`expiresAfter`. Serializes to the JSON the
/// `/exchange` endpoint takes — and the WS `post` payload wraps (`post_request`). Built once on the
/// control plane; the engine never constructs wire JSON (CLAUDE §5.4).
#[derive(Clone, Debug, Serialize)]
pub struct ExchangeRequest {
    action: L1Action,
    nonce: u64,
    signature: Signature,
    #[serde(rename = "vaultAddress", skip_serializing_if = "Option::is_none")]
    vault_address: Option<String>,
    #[serde(rename = "expiresAfter", skip_serializing_if = "Option::is_none")]
    expires_after: Option<u64>,
}

impl ExchangeRequest {
    /// Sign `action` with `wallet` at `nonce` and bundle the wire request. `vault` mirrors the
    /// action-hash vault byte (and is sent lowercase-hex); `expires_after` arms `expiresAfter` —
    /// omit it unless deliberate, since a stale fire costs 5× the rate limit (HYPERLIQUID §5).
    pub fn sign(
        wallet: &AgentWallet,
        action: L1Action,
        nonce: u64,
        vault: Option<Address>,
        expires_after: Option<u64>,
    ) -> Result<Self, SignError> {
        let signature = wallet.sign_l1(&action, nonce, vault, expires_after)?;
        Ok(Self {
            action,
            nonce,
            signature,
            vault_address: vault.map(|a| format!("{a:#x}")),
            expires_after,
        })
    }

    /// The signing nonce (also the wire `nonce`).
    pub fn nonce(&self) -> u64 {
        self.nonce
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::network::Network;
    use crate::order_action::OrderAction;
    use crate::order_wire::OrderWire;
    use crate::tif::Tif;

    const KEY: &str = "0x0123456789012345678901234567890123456789012345678901234567890123";

    fn order() -> L1Action {
        L1Action::Order(OrderAction::new(vec![OrderWire::new(
            1,
            true,
            "100".to_string(),
            "100".to_string(),
            false,
            Tif::Gtc,
            None,
        )]))
    }

    #[test]
    fn body_matches_the_sdk_order_vector_with_no_vault_or_expiry() {
        let wallet = AgentWallet::from_hex(KEY, Network::Mainnet).unwrap();
        let request = ExchangeRequest::sign(&wallet, order(), 0, None, None).unwrap();
        let value = serde_json::to_value(&request).unwrap();
        // Reproduces SDK test_l1_action_signing_order_matches (mainnet r/s/v), no extra keys.
        assert_eq!(
            value,
            json!({
                "action": {"type": "order", "orders": [{"a": 1, "b": true, "p": "100", "s": "100", "r": false, "t": {"limit": {"tif": "Gtc"}}}], "grouping": "na"},
                "nonce": 0,
                "signature": {
                    "r": "0xd65369825a9df5d80099e513cce430311d7d26ddf477f5b3a33d2806b100d78e",
                    "s": "0x2b54116ff64054968aa237c20ca9ff68000f977c93289157748a3162b6ea940e",
                    "v": 28
                }
            })
        );
    }

    #[test]
    fn a_vault_serializes_lowercase_hex_under_vault_address() {
        let wallet = AgentWallet::from_hex(KEY, Network::Mainnet).unwrap();
        let vault: Address = "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
            .parse()
            .unwrap();
        let request = ExchangeRequest::sign(&wallet, order(), 7, Some(vault), None).unwrap();
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(
            value["vaultAddress"],
            "0x1719884eb866cb12b2287399b15f7db5e7d775ea"
        );
        assert_eq!(value["nonce"], 7);
        assert!(value.get("expiresAfter").is_none());
    }
}
