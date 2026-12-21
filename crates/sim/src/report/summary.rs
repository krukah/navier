use std::fmt;

use base::MonoInstant;

use crate::float::Float;
use crate::report::{AssetReport, EquityCurve};

/// A backtest run's P&L summary. Total `PnL` decomposes into realized + funding − fees +
/// unrealized. Drawdown and total/realized `PnL` are the trustworthy headline; Sharpe is
/// resampled to a 1s grid and is only indicative on short sessions (`sharpe_n` is the period
/// count). Fees are reported with the configured maker rate, since the maker-fee **sign is
/// unverified** against the live HL schedule (a sign error flips the fee component).
#[derive(Clone, Debug)]
pub struct Report {
    total: f64,
    realized: f64,
    unrealized: f64,
    fees: f64,
    funding: f64,
    fills: u64,
    placed: u64,
    maker_rate: f64,
    max_drawdown: f64,
    sharpe: Option<f64>,
    sharpe_n: usize,
    liquidated: bool,
    per_asset: Vec<AssetReport>,
}

impl Report {
    /// Assemble a report from the aggregate ledger totals, the venue's `placed` count, the
    /// configured `maker_rate`, the sampled `equity` series, and per-asset attribution.
    #[must_use]
    #[allow(clippy::too_many_arguments, reason = "the report assembles each ledger total the run produced")]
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
        liquidated: bool,
    ) -> Self {
        let curve = EquityCurve::new(equity);
        let (sharpe, sharpe_n) = curve.sharpe();
        Self {
            total: realized + funding - fees + unrealized,
            realized,
            unrealized,
            fees,
            funding,
            fills,
            placed,
            maker_rate,
            max_drawdown: curve.max_drawdown(),
            sharpe,
            sharpe_n,
            liquidated,
            per_asset,
        }
    }

    /// Fills per order placed.
    #[must_use]
    pub fn fill_ratio(&self) -> f64 {
        if self.placed() == 0 {
            0.0
        } else {
            Float::count(self.fills()) / Float::count(self.placed())
        }
    }

    /// Realized + funding − fees + unrealized.
    #[must_use]
    pub fn total(&self) -> f64 {
        self.total
    }

    /// Realized `PnL` from closed quantity.
    #[must_use]
    pub fn realized(&self) -> f64 {
        self.realized
    }

    /// Mark-to-market `PnL` on the open position.
    #[must_use]
    pub fn unrealized(&self) -> f64 {
        self.unrealized
    }

    /// Fees paid (signed; negative = net rebate).
    #[must_use]
    pub fn fees(&self) -> f64 {
        self.fees
    }

    /// Funding accrued (signed; positive = received).
    #[must_use]
    pub fn funding(&self) -> f64 {
        self.funding
    }

    /// Own fills.
    #[must_use]
    pub fn fills(&self) -> u64 {
        self.fills
    }

    /// Orders placed (Place + `BatchModify` lines) — the fill-ratio denominator.
    #[must_use]
    pub fn placed(&self) -> u64 {
        self.placed
    }

    /// Configured maker fee rate (fraction of notional; negative = rebate) — for the caveat.
    #[must_use]
    pub fn maker_rate(&self) -> f64 {
        self.maker_rate
    }

    /// Maximum peak-to-trough equity decline (absolute).
    #[must_use]
    pub fn max_drawdown(&self) -> f64 {
        self.max_drawdown
    }

    /// Annualized Sharpe on a 1s-resampled equity series (`None` if degenerate).
    #[must_use]
    pub fn sharpe(&self) -> Option<f64> {
        self.sharpe
    }

    /// Number of 1s return periods behind `sharpe` (small ⇒ indicative only).
    #[must_use]
    pub fn sharpe_n(&self) -> usize {
        self.sharpe_n
    }

    /// Whether the account was force-liquidated during the run — if so, `PnL` after the blow-up is
    /// meaningless and the run should not be compared against survivors.
    #[must_use]
    pub fn liquidated(&self) -> bool {
        self.liquidated
    }

    /// Per-instrument attribution.
    #[must_use]
    pub fn per_asset(&self) -> &[AssetReport] {
        &self.per_asset
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "── backtest ──────────────────────────────────")?;
        writeln!(f, "  total PnL      {:>14.2}", self.total())?;
        writeln!(f, "    realized     {:>14.2}", self.realized())?;
        writeln!(f, "    unrealized   {:>14.2}", self.unrealized())?;
        writeln!(
            f,
            "    fees         {:>14.2}   (maker rate {:.5} — sign unverified vs HL)",
            self.fees(),
            self.maker_rate()
        )?;
        writeln!(f, "    funding      {:>14.2}", self.funding())?;
        writeln!(f, "  fills {} / {} placed   (fill ratio {:.3})", self.fills(), self.placed(), self.fill_ratio())?;
        writeln!(f, "  max drawdown   {:>14.2}", self.max_drawdown())?;
        if self.liquidated() {
            writeln!(f, "  ⚠ LIQUIDATED — account blew up; PnL past the wall is meaningless")?;
        }
        match self.sharpe() {
            Some(s) => writeln!(
                f,
                "  sharpe (1s)    {:>14.2}   (n={}{})",
                s,
                self.sharpe_n(),
                if self.sharpe_n() < 100 { ", low-N — indicative" } else { "" }
            )?,
            None => writeln!(f, "  sharpe (1s)              n/a")?,
        }
        writeln!(f, "  per asset:")?;
        for a in self.per_asset() {
            writeln!(
                f,
                "    asset {:>2}: pos {:>10.4} (max |{:.4}|)  realized {:>10.2}  fees {:>8.2}  funding {:>8.2}  fills {}",
                a.asset().index(),
                a.position(),
                a.max_abs_position(),
                a.realized(),
                a.fees(),
                a.funding(),
                a.fills(),
            )?;
        }
        write!(f, "──────────────────────────────────────────────")
    }
}
