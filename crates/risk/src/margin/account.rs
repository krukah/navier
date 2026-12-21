//! The account-level margin summary the [`MarginGuard`](crate::MarginGuard) reads.

/// Cross-margin health, summarized once per tick across the whole account (cross liquidation is
/// account-global). Built live from the venue's `clearinghouseState` (`accountValue`,
/// `crossMaintenanceMarginUsed`) or, in sim, from the ledger. Mark drives these, never oracle.
#[derive(Clone, Copy, Debug)]
pub struct AccountMargin {
    account_value: f64,
    maintenance_margin: f64,
}

impl AccountMargin {
    /// Summarize from account value and total maintenance margin (USD).
    #[must_use]
    pub fn new(account_value: f64, maintenance_margin: f64) -> Self {
        Self {
            account_value,
            maintenance_margin,
        }
    }

    /// Account value (collateral + uPnL), USD.
    #[must_use]
    pub fn account_value(self) -> f64 {
        self.account_value
    }

    /// Total maintenance margin required, USD.
    #[must_use]
    pub fn maintenance_margin(self) -> f64 {
        self.maintenance_margin
    }

    /// Maintenance-margin health `maintenance_margin / account_value`: `0` flat, `→ 1` approaching
    /// liquidation, `≥ 1` past it. A non-positive account value with margin owed is already
    /// underwater, reported as [`f64::INFINITY`]. `0` when no margin is owed.
    #[must_use]
    pub fn ratio(self) -> f64 {
        if self.maintenance_margin() <= 0.0 {
            0.0
        } else if self.account_value() <= 0.0 {
            f64::INFINITY
        } else {
            self.maintenance_margin() / self.account_value()
        }
    }
}
