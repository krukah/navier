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
    pub fn account_value(&self) -> f64 {
        self.account_value
    }

    /// Withdrawable margin in USDC.
    pub fn withdrawable(&self) -> f64 {
        self.withdrawable
    }

    /// Cross maintenance margin currently used (USDC) — the floor account value may not cross.
    pub fn maintenance_margin(&self) -> f64 {
        self.maintenance_margin
    }

    /// Total initial margin currently committed across positions (USDC).
    pub fn total_margin_used(&self) -> f64 {
        self.total_margin_used
    }

    /// Total position notional across the book (USDC).
    pub fn total_ntl_pos(&self) -> f64 {
        self.total_ntl_pos
    }

    /// The open positions.
    pub fn positions(&self) -> &[AccountPosition] {
        &self.positions
    }

    /// Maintenance-margin health: `maintenance_margin / account_value`. Liquidation territory at
    /// `1.0`; the single number to watch. `0` when account value is zero.
    pub fn margin_ratio(&self) -> f64 {
        self.over_account_value(self.maintenance_margin())
    }

    /// Effective account leverage: `total_ntl_pos / account_value`. This — not the per-asset leverage
    /// *setting* — is what actually governs liquidation distance for a cross account.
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
