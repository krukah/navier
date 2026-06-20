//! The backtest P&L summary (RESEARCH §3) — a plain report DTO with a human-readable `Display`.

use std::fmt;

use base::{AssetId, MonoInstant};

const SECS_PER_YEAR: f64 = 365.0 * 24.0 * 3600.0;
const NS_PER_SEC: u64 = 1_000_000_000;

/// Per-instrument attribution within a [`Report`].
#[derive(Clone, Debug)]
pub struct AssetReport {
    /// Instrument.
    pub asset: AssetId,
    /// Final signed position (units).
    pub position: f64,
    /// Largest absolute position held (units).
    pub max_abs_position: f64,
    /// Realized PnL.
    pub realized: f64,
    /// Fees paid (signed; negative = net rebate).
    pub fees: f64,
    /// Funding accrued (signed; positive = received).
    pub funding: f64,
    /// Own fills.
    pub fills: u64,
}

/// A backtest run's P&L summary. Total PnL decomposes into realized + funding − fees +
/// unrealized. Drawdown and total/realized PnL are the trustworthy headline; Sharpe is
/// resampled to a 1s grid and is only indicative on short sessions (`sharpe_n` is the period
/// count). Fees are reported separately with the configured maker rate, since the maker-fee
/// **sign is TODO-VERIFY** against the live HL schedule (a sign error flips the fee component).
#[derive(Clone, Debug)]
pub struct Report {
    /// Realized + funding − fees + unrealized.
    pub total: f64,
    /// Realized PnL from closed quantity.
    pub realized: f64,
    /// Mark-to-market PnL on the open position.
    pub unrealized: f64,
    /// Fees paid (signed; negative = net rebate).
    pub fees: f64,
    /// Funding accrued (signed; positive = received).
    pub funding: f64,
    /// Own fills.
    pub fills: u64,
    /// Orders placed (Place + BatchModify lines) — the fill-ratio denominator.
    pub placed: u64,
    /// Configured maker fee rate (fraction of notional; negative = rebate) — for the caveat.
    pub maker_rate: f64,
    /// Maximum peak-to-trough equity decline (absolute).
    pub max_drawdown: f64,
    /// Annualized Sharpe on a 1s-resampled equity series (`None` if degenerate).
    pub sharpe: Option<f64>,
    /// Number of 1s return periods behind `sharpe` (small ⇒ indicative only).
    pub sharpe_n: usize,
    /// Per-instrument attribution.
    pub per_asset: Vec<AssetReport>,
}

impl Report {
    /// Assemble a report from the aggregate ledger totals, the venue's `placed` count, the
    /// configured `maker_rate`, the sampled `equity` series, and per-asset attribution.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        realized: f64,
        unrealized: f64,
        fees: f64,
        funding: f64,
        fills: u64,
        placed: u64,
        maker_rate: f64,
        equity: &[(MonoInstant, f64)],
        per_asset: Vec<AssetReport>,
    ) -> Self {
        let (sharpe, sharpe_n) = sharpe(equity);
        Self {
            total: realized + funding - fees + unrealized,
            realized,
            unrealized,
            fees,
            funding,
            fills,
            placed,
            maker_rate,
            max_drawdown: max_drawdown(equity),
            sharpe,
            sharpe_n,
            per_asset,
        }
    }

    /// Fills per order placed.
    pub fn fill_ratio(&self) -> f64 {
        if self.placed == 0 {
            0.0
        } else {
            self.fills as f64 / self.placed as f64
        }
    }
}

/// Maximum peak-to-trough decline of the equity series (absolute, in PnL units).
fn max_drawdown(equity: &[(MonoInstant, f64)]) -> f64 {
    let mut peak = f64::MIN;
    let mut worst: f64 = 0.0;
    for &(_, e) in equity {
        peak = peak.max(e);
        worst = worst.max(peak - e);
    }
    if worst.is_finite() { worst } else { 0.0 }
}

/// Annualized Sharpe from the equity series resampled to one point per second (last value in
/// each second), returning `(ratio, n_return_periods)`. `None` when there are too few periods or
/// no variance.
fn sharpe(equity: &[(MonoInstant, f64)]) -> (Option<f64>, usize) {
    // Resample: last equity within each 1s bucket, in order.
    let mut grid: Vec<f64> = Vec::new();
    let mut cur_bucket: Option<u64> = None;
    for &(t, e) in equity {
        let bucket = t.nanos() / NS_PER_SEC;
        if cur_bucket == Some(bucket) {
            *grid.last_mut().unwrap() = e;
        } else {
            cur_bucket = Some(bucket);
            grid.push(e);
        }
    }
    let returns: Vec<f64> = grid.windows(2).map(|w| w[1] - w[0]).collect();
    let n = returns.len();
    if n < 2 {
        return (None, n);
    }
    let mean = returns.iter().sum::<f64>() / n as f64;
    let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0);
    let std = var.sqrt();
    if std <= 0.0 {
        return (None, n);
    }
    (Some(mean / std * SECS_PER_YEAR.sqrt()), n)
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "── backtest ──────────────────────────────────")?;
        writeln!(f, "  total PnL      {:>14.2}", self.total)?;
        writeln!(f, "    realized     {:>14.2}", self.realized)?;
        writeln!(f, "    unrealized   {:>14.2}", self.unrealized)?;
        writeln!(
            f,
            "    fees         {:>14.2}   (maker rate {:.5} — sign TODO-VERIFY vs HL)",
            self.fees, self.maker_rate
        )?;
        writeln!(f, "    funding      {:>14.2}", self.funding)?;
        writeln!(
            f,
            "  fills {} / {} placed   (fill ratio {:.3})",
            self.fills,
            self.placed,
            self.fill_ratio()
        )?;
        writeln!(f, "  max drawdown   {:>14.2}", self.max_drawdown)?;
        match self.sharpe {
            Some(s) => writeln!(
                f,
                "  sharpe (1s)    {:>14.2}   (n={}{})",
                s,
                self.sharpe_n,
                if self.sharpe_n < 100 {
                    ", low-N — indicative"
                } else {
                    ""
                }
            )?,
            None => writeln!(f, "  sharpe (1s)              n/a")?,
        }
        writeln!(f, "  per asset:")?;
        for a in &self.per_asset {
            writeln!(
                f,
                "    asset {:>2}: pos {:>10.4} (max |{:.4}|)  realized {:>10.2}  fees {:>8.2}  funding {:>8.2}  fills {}",
                a.asset.index(),
                a.position,
                a.max_abs_position,
                a.realized,
                a.fees,
                a.funding,
                a.fills,
            )?;
        }
        write!(f, "──────────────────────────────────────────────")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(vals: &[(u64, f64)]) -> Vec<(MonoInstant, f64)> {
        vals.iter()
            .map(|&(t, e)| (MonoInstant::new(t), e))
            .collect()
    }

    #[test]
    fn drawdown_is_the_largest_peak_to_trough() {
        // 0 → 10 (peak) → 4 (dd 6) → 7 → 2 (dd from 10 = 8).
        let s = series(&[(0, 0.0), (1, 10.0), (2, 4.0), (3, 7.0), (4, 2.0)]);
        assert!((max_drawdown(&s) - 8.0).abs() <= 1e-9);
    }

    #[test]
    fn sharpe_is_none_with_too_few_or_flat_returns() {
        assert_eq!(sharpe(&series(&[(0, 1.0)])).0, None);
        // Flat equity across seconds ⇒ zero variance ⇒ None.
        let flat = series(&[(0, 5.0), (NS_PER_SEC, 5.0), (2 * NS_PER_SEC, 5.0)]);
        assert_eq!(sharpe(&flat).0, None);
    }

    #[test]
    fn sharpe_resamples_to_one_point_per_second() {
        // Two samples in second 0 (last wins), then seconds 1 and 2 → grid [1,3,6], returns [2,3].
        let s = series(&[
            (0, 0.0),
            (NS_PER_SEC / 2, 1.0),
            (NS_PER_SEC, 3.0),
            (2 * NS_PER_SEC, 6.0),
        ]);
        let (ratio, n) = sharpe(&s);
        assert_eq!(n, 2); // varying returns ⇒ non-zero variance
        assert!(ratio.is_some());
    }
}
