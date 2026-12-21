//! `userFills` REST query → cumulative fee / realized-PnL / volume totals for the observability
//! poll. Venue-derived, so the figures survive a process restart (unlike a process-local counter).
//! Control plane, never the hot path; venue decimal strings parsed to plain `f64` at the edge.

use serde::Deserialize;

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
    pub fn realized_pnl(&self) -> f64 {
        self.realized_pnl
    }

    /// Fees paid summed across fills, USDC (signed; a maker rebate is negative).
    pub fn fees(&self) -> f64 {
        self.fees
    }

    /// Traded notional (Σ `px·sz`), USDC.
    pub fn notional(&self) -> f64 {
        self.notional
    }

    /// Number of fills summed.
    pub fn count(&self) -> u64 {
        self.count
    }
}

/// One `userFills` element — only the fields we total. REST stays tolerant (no
/// `deny_unknown_fields`): the venue adds fill fields over time and a missing one must not blank the
/// whole P&L poll.
#[derive(Deserialize)]
struct RawFill {
    px: String,
    sz: String,
    fee: String,
    #[serde(rename = "closedPnl", default)]
    closed_pnl: String,
}

/// Parse a `userFills` response body (a JSON array) into [`FillTotals`].
pub fn parse_fill_totals(body: &str) -> Result<FillTotals, MetaError> {
    let raw: Vec<RawFill> = serde_json::from_str(body)?;
    let mut totals = FillTotals::default();
    for f in &raw {
        let px: f64 = f.px.parse().unwrap_or(0.0);
        let sz: f64 = f.sz.parse().unwrap_or(0.0);
        totals.realized_pnl += f.closed_pnl.parse().unwrap_or(0.0);
        totals.fees += f.fee.parse().unwrap_or(0.0);
        totals.notional += px * sz;
    }
    totals.count = raw.len() as u64;
    Ok(totals)
}

/// Fetch and total `userFills` for `user` from the `info` endpoint. The venue returns up to the most
/// recent 2000 fills, so the totals are cumulative within that window — enough for a soak; an
/// unbounded sum would page `userFillsByTime` (follow-up).
pub async fn fill_totals(info_url: &str, user: &str) -> Result<FillTotals, MetaError> {
    let body = reqwest::Client::new()
        .post(info_url)
        .json(&serde_json::json!({ "type": "userFills", "user": user }))
        .send()
        .await?
        .text()
        .await?;
    parse_fill_totals(&body)
}

#[cfg(test)]
mod tests {
    use super::parse_fill_totals;

    #[test]
    fn totals_sum_fee_realized_and_notional() {
        let body = r#"[
            {"coin":"ETH","px":"2000","sz":"0.5","fee":"0.10","closedPnl":"1.5","side":"B"},
            {"coin":"ETH","px":"2100","sz":"0.5","fee":"-0.04","closedPnl":"-0.5"}
        ]"#;
        let t = parse_fill_totals(body).unwrap();
        assert_eq!(t.count(), 2);
        assert!((t.realized_pnl() - 1.0).abs() < 1e-9);
        assert!((t.fees() - 0.06).abs() < 1e-9);
        assert!((t.notional() - (2000.0 * 0.5 + 2100.0 * 0.5)).abs() < 1e-6);
    }

    #[test]
    fn empty_fills_are_zero() {
        let t = parse_fill_totals("[]").unwrap();
        assert_eq!(t, super::FillTotals::default());
    }
}
