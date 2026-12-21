//! `userFills` REST query → cumulative fee / realized-PnL / volume totals for the observability
//! poll. Venue-derived, so the figures survive a process restart (unlike a process-local counter).
//! Control plane, never the hot path; venue decimal strings parsed to plain `f64` at the edge.

use crate::Info;
use crate::account::RawFill;
use crate::errors::MetaError;

/// Cumulative totals over the fills the venue returned: realized (closed) `PnL`, fees paid, traded
/// notional, and the fill count. All USDC `f64` — reporting, off the order path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FillTotals {
    realized_pnl: f64,
    fees: f64,
    notional: f64,
    count: u64,
}

impl FillTotals {
    /// Realized (closed) `PnL` summed across fills, USDC.
    #[must_use]
    pub fn realized_pnl(&self) -> f64 {
        self.realized_pnl
    }

    /// Fees paid summed across fills, USDC (signed; a maker rebate is negative).
    #[must_use]
    pub fn fees(&self) -> f64 {
        self.fees
    }

    /// Traded notional (Σ `px·sz`), USDC.
    #[must_use]
    pub fn notional(&self) -> f64 {
        self.notional
    }

    /// Number of fills summed.
    #[must_use]
    pub fn count(&self) -> u64 {
        self.count
    }
}

impl FillTotals {
    /// Parse a `userFills` response body (a JSON array) into totals.
    pub fn parse(body: &str) -> Result<Self, MetaError> {
        let raw = serde_json::from_str::<Vec<RawFill>>(body)?;
        Ok(Self {
            realized_pnl: raw.iter().fold(0.0, |sum, fill| sum + fill.closed_pnl()),
            fees: raw.iter().fold(0.0, |sum, fill| sum + fill.fee()),
            notional: raw.iter().fold(0.0, |sum, fill| sum + fill.notional()),
            count: raw.len() as u64,
        })
    }
}

impl Info {
    /// Fetch and total `userFills` for `user`. The venue returns at most the latest 2000 fills, so
    /// the totals are cumulative within that window; an unbounded sum would page `userFillsByTime`.
    pub async fn fill_totals(&self, user: &str) -> Result<FillTotals, MetaError> {
        let body = self
            .query(&serde_json::json!({ "type": "userFills", "user": user }))
            .await?;
        FillTotals::parse(&body)
    }
}

#[cfg(test)]
mod tests {
    use super::FillTotals;

    #[test]
    fn totals_sum_fee_realized_and_notional() {
        let body = r#"[
            {"coin":"ETH","px":"2000","sz":"0.5","fee":"0.10","closedPnl":"1.5","side":"B"},
            {"coin":"ETH","px":"2100","sz":"0.5","fee":"-0.04","closedPnl":"-0.5"}
        ]"#;
        let t = FillTotals::parse(body).unwrap();
        assert_eq!(t.count(), 2);
        assert!((t.realized_pnl() - 1.0).abs() < 1e-9);
        assert!((t.fees() - 0.06).abs() < 1e-9);
        assert!((t.notional() - (2000.0 * 0.5 + 2100.0 * 0.5)).abs() < 1e-6);
    }

    #[test]
    fn empty_fills_are_zero() {
        let t = FillTotals::parse("[]").unwrap();
        assert_eq!(t, FillTotals::default());
    }
}
