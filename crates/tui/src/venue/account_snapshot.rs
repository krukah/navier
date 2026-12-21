//! The account snapshot shown in the cockpit header.

use crate::venue::Position;

/// Account margin summary plus open positions, queried on demand for the cockpit header.
#[derive(Clone, Debug, Default)]
pub struct AccountSnapshot {
    account_value: f64,
    margin_ratio: f64,
    positions: Vec<Position>,
}

impl AccountSnapshot {
    /// Build a snapshot.
    #[must_use]
    pub fn new(account_value: f64, margin_ratio: f64, positions: Vec<Position>) -> Self {
        Self {
            account_value,
            margin_ratio,
            positions,
        }
    }

    /// Total account value in USDC (margin + uPnL).
    #[must_use]
    pub fn account_value(&self) -> f64 {
        self.account_value
    }

    /// Maintenance-margin health: `maintenance_margin / account_value`. Liquidation at `1.0`.
    #[must_use]
    pub fn margin_ratio(&self) -> f64 {
        self.margin_ratio
    }

    /// The open positions.
    #[must_use]
    pub fn positions(&self) -> &[Position] {
        &self.positions
    }
}
