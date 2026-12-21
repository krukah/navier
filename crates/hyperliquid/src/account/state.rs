use crate::Info;
use crate::account::{AccountPosition, RawMargin, RawState};
use crate::errors::MetaError;

/// Account margin summary plus open positions.
pub struct AccountState {
    account_value: f64,
    withdrawable: f64,
    maintenance_margin: f64,
    total_margin_used: f64,
    total_ntl_pos: f64,
    positions: Vec<AccountPosition>,
}

impl AccountState {
    /// Total account value in USDC (margin + uPnL).
    #[must_use]
    pub fn account_value(&self) -> f64 {
        self.account_value
    }

    /// Withdrawable margin in USDC.
    #[must_use]
    pub fn withdrawable(&self) -> f64 {
        self.withdrawable
    }

    /// Cross maintenance margin currently used (USDC) — the floor account value may not cross.
    #[must_use]
    pub fn maintenance_margin(&self) -> f64 {
        self.maintenance_margin
    }

    /// Total initial margin currently committed across positions (USDC).
    #[must_use]
    pub fn total_margin_used(&self) -> f64 {
        self.total_margin_used
    }

    /// Total position notional across the book (USDC).
    #[must_use]
    pub fn total_ntl_pos(&self) -> f64 {
        self.total_ntl_pos
    }

    /// The open positions.
    #[must_use]
    pub fn positions(&self) -> &[AccountPosition] {
        &self.positions
    }

    /// Maintenance-margin health: `maintenance_margin / account_value`. Liquidation territory at
    /// `1.0`; the single number to watch. `0` when account value is zero.
    #[must_use]
    pub fn margin_ratio(&self) -> f64 {
        self.over_account_value(self.maintenance_margin())
    }

    /// Effective account leverage: `total_ntl_pos / account_value`. This — not the per-asset leverage
    /// *setting* — is what actually governs liquidation distance for a cross account.
    #[must_use]
    pub fn effective_leverage(&self) -> f64 {
        self.over_account_value(self.total_ntl_pos())
    }

    /// `x / account_value`, guarding the empty-account divide-by-zero (returns `0`).
    fn over_account_value(&self, x: f64) -> f64 {
        if self.account_value() == 0.0 { 0.0 } else { x / self.account_value() }
    }
}

impl AccountState {
    /// Parse a `clearinghouseState` response body (strings → `f64`).
    pub fn parse(body: &str) -> Result<Self, MetaError> {
        Ok(Self::from(serde_json::from_str::<RawState>(body)?))
    }
}

impl From<RawState> for AccountState {
    fn from(raw: RawState) -> Self {
        let RawState {
            margin_summary,
            withdrawable,
            cross_maintenance_margin_used,
            asset_positions,
        } = raw;
        let RawMargin {
            account_value,
            total_margin_used,
            total_ntl_pos,
        } = margin_summary;
        Self {
            account_value: account_value.parse().unwrap_or(0.0),
            withdrawable: withdrawable.parse().unwrap_or(0.0),
            maintenance_margin: cross_maintenance_margin_used.parse().unwrap_or(0.0),
            total_margin_used: total_margin_used.parse().unwrap_or(0.0),
            total_ntl_pos: total_ntl_pos.parse().unwrap_or(0.0),
            positions: asset_positions
                .into_iter()
                .map(|a| AccountPosition::from(a.position))
                .collect(),
        }
    }
}

impl Info {
    /// Fetch and parse `clearinghouseState` for `user`.
    pub async fn account_state(&self, user: &str) -> Result<AccountState, MetaError> {
        let body = self
            .query(&serde_json::json!({ "type": "clearinghouseState", "user": user }))
            .await?;
        AccountState::parse(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::AccountState;

    #[test]
    fn parses_margin_and_positions() {
        let body = r#"{
            "marginSummary": {"accountValue": "999.09", "totalMarginUsed": "20.0", "totalNtlPos": "400.0"},
            "crossMaintenanceMarginUsed": "10.0",
            "withdrawable": "991.65",
            "assetPositions": [
                {"position": {
                    "coin": "ETH", "szi": "-0.0434", "unrealizedPnl": "0.104",
                    "entryPx": "2400.0", "positionValue": "104.0", "liquidationPx": "4800.0",
                    "leverage": {"type": "cross", "value": 20}, "maxLeverage": 25
                }}
            ]
        }"#;
        let s = AccountState::parse(body).unwrap();
        assert_eq!(s.account_value(), 999.09);
        assert_eq!(s.withdrawable(), 991.65);
        assert_eq!(s.maintenance_margin(), 10.0);
        assert_eq!(s.total_ntl_pos(), 400.0);
        assert!((s.margin_ratio() - 10.0 / 999.09).abs() < 1e-9);
        assert!((s.effective_leverage() - 400.0 / 999.09).abs() < 1e-9);
        assert_eq!(s.positions().len(), 1);
        let p = &s.positions()[0];
        assert_eq!(p.coin(), "ETH");
        assert_eq!(p.szi(), -0.0434);
        assert_eq!(p.unrealized_pnl(), 0.104);
        assert_eq!(p.entry_px(), 2400.0);
        assert_eq!(p.liquidation_px(), Some(4800.0));
        assert_eq!(p.leverage(), 20.0);
        assert_eq!(p.max_leverage(), 25.0);
    }

    #[test]
    fn tolerates_missing_margin_fields() {
        // Older / minimal shape — must still parse (REST clearinghouseState stays tolerant).
        let body = r#"{
            "marginSummary": {"accountValue": "1000"},
            "withdrawable": "1000",
            "assetPositions": [
                {"position": {"coin": "ETH", "szi": "-0.0434", "unrealizedPnl": "0.104"}}
            ]
        }"#;
        let s = AccountState::parse(body).unwrap();
        assert_eq!(s.maintenance_margin(), 0.0);
        assert_eq!(s.margin_ratio(), 0.0_f64.max(0.0));
        let p = &s.positions()[0];
        assert_eq!(p.liquidation_px(), None);
        assert_eq!(p.liquidation_distance(), None);
    }

    #[test]
    fn flat_account_has_no_positions() {
        let body = r#"{"marginSummary":{"accountValue":"1000"},"withdrawable":"1000","assetPositions":[]}"#;
        let s = AccountState::parse(body).unwrap();
        assert!(s.positions().is_empty());
        assert_eq!(s.account_value(), 1000.0);
        assert_eq!(s.effective_leverage(), 0.0);
    }
}
