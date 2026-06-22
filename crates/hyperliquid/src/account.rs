//! The `clearinghouseState` info query: account margin summary + open positions, for the live
//! trader's observability poll (control plane, never the hot path). Venue strings are parsed to
//! plain `f64` at the edge — these feed Grafana gauges, not the order path.

use serde::Deserialize;

use crate::errors::MetaError;

/// One open perp position from `clearinghouseState`.
pub struct AccountPosition {
    coin: String,
    szi: f64,
    unrealized_pnl: f64,
}

impl AccountPosition {
    /// The instrument symbol (e.g. `"ETH"`).
    pub fn coin(&self) -> &str {
        &self.coin
    }

    /// Signed position size (`szi`): positive long, negative short.
    pub fn szi(&self) -> f64 {
        self.szi
    }

    /// Unrealized PnL in USDC.
    pub fn unrealized_pnl(&self) -> f64 {
        self.unrealized_pnl
    }
}

/// Account margin summary plus open positions.
pub struct AccountState {
    account_value: f64,
    withdrawable: f64,
    positions: Vec<AccountPosition>,
}

impl AccountState {
    /// Total account value in USDC (margin + uPnL).
    pub fn account_value(&self) -> f64 {
        self.account_value
    }

    /// Withdrawable margin in USDC.
    pub fn withdrawable(&self) -> f64 {
        self.withdrawable
    }

    /// The open positions.
    pub fn positions(&self) -> &[AccountPosition] {
        &self.positions
    }
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "marginSummary")]
    margin_summary: Margin,
    withdrawable: String,
    #[serde(rename = "assetPositions")]
    asset_positions: Vec<AssetPosition>,
}

#[derive(Deserialize)]
struct Margin {
    #[serde(rename = "accountValue")]
    account_value: String,
}

#[derive(Deserialize)]
struct AssetPosition {
    position: RawPosition,
}

#[derive(Deserialize)]
struct RawPosition {
    coin: String,
    szi: String,
    #[serde(rename = "unrealizedPnl")]
    unrealized_pnl: String,
}

/// Parse a `clearinghouseState` response body into an [`AccountState`] (strings → `f64`).
pub fn parse_account_state(body: &str) -> Result<AccountState, MetaError> {
    let raw: Raw = serde_json::from_str(body)?;
    Ok(AccountState {
        account_value: raw.margin_summary.account_value.parse().unwrap_or(0.0),
        withdrawable: raw.withdrawable.parse().unwrap_or(0.0),
        positions: raw
            .asset_positions
            .into_iter()
            .map(|a| AccountPosition {
                coin: a.position.coin,
                szi: a.position.szi.parse().unwrap_or(0.0),
                unrealized_pnl: a.position.unrealized_pnl.parse().unwrap_or(0.0),
            })
            .collect(),
    })
}

/// Fetch and parse `clearinghouseState` for `user` from the `info` endpoint.
pub async fn account_state(info_url: &str, user: &str) -> Result<AccountState, MetaError> {
    let body = reqwest::Client::new()
        .post(info_url)
        .json(&serde_json::json!({ "type": "clearinghouseState", "user": user }))
        .send()
        .await?
        .text()
        .await?;
    parse_account_state(&body)
}

#[cfg(test)]
mod tests {
    use super::parse_account_state;

    #[test]
    fn parses_margin_and_positions() {
        let body = r#"{
            "marginSummary": {"accountValue": "999.09"},
            "withdrawable": "991.65",
            "assetPositions": [
                {"position": {"coin": "ETH", "szi": "-0.0434", "unrealizedPnl": "0.104"}}
            ]
        }"#;
        let s = parse_account_state(body).unwrap();
        assert_eq!(s.account_value(), 999.09);
        assert_eq!(s.withdrawable(), 991.65);
        assert_eq!(s.positions().len(), 1);
        assert_eq!(s.positions()[0].coin(), "ETH");
        assert_eq!(s.positions()[0].szi(), -0.0434);
        assert_eq!(s.positions()[0].unrealized_pnl(), 0.104);
    }

    #[test]
    fn flat_account_has_no_positions() {
        let body = r#"{"marginSummary":{"accountValue":"1000"},"withdrawable":"1000","assetPositions":[]}"#;
        let s = parse_account_state(body).unwrap();
        assert!(s.positions().is_empty());
        assert_eq!(s.account_value(), 1000.0);
    }
}
