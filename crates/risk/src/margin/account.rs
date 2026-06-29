//! The account-level margin summary the [`MarginGuard`](crate::MarginGuard) reads (RISK §3.3).

/// Cross-margin health, summarized once per tick across the whole account (cross liquidation is
/// account-global, not per-instrument — RISK §3.3, HYPERLIQUID.md §12.4). Built live from the
/// venue's `clearinghouseState` fields (`accountValue`, `crossMaintenanceMarginUsed`) or, in sim,
/// from the ledger. Mark drives these — never oracle (§8).
#[derive(Clone, Copy, Debug)]
pub struct AccountMargin {
    account_value: f64,
    maintenance_margin: f64,
}

impl AccountMargin {
    /// Summarize from account value and total maintenance margin (USD).
    pub fn new(account_value: f64, maintenance_margin: f64) -> Self {
        Self {
            account_value,
            maintenance_margin,
        }
    }

    /// Account value (collateral + uPnL), USD.
    pub fn account_value(self) -> f64 {
        self.account_value
    }

    /// Total maintenance margin required, USD.
    pub fn maintenance_margin(self) -> f64 {
        self.maintenance_margin
    }

    /// Maintenance-margin health `maintenance_margin / account_value`: `0` flat, `→ 1` approaching
    /// liquidation, `≥ 1` past it. A non-positive account value with margin owed is already
    /// underwater, reported as [`f64::INFINITY`]. `0` when no margin is owed.
    pub fn ratio(self) -> f64 {
        if self.maintenance_margin <= 0.0 {
            0.0
        } else if self.account_value <= 0.0 {
            f64::INFINITY
        } else {
            self.maintenance_margin / self.account_value
        }
    }
}
