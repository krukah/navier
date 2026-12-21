//! Backtest P&L accounting: position, realized/unrealized `PnL`, fees, and funding, per
//! instrument. `f64` is appropriate here: this is accounting, off the order path.

use std::collections::BTreeMap;

use base::{AssetId, MonoInstant, Pxx, Qty, Side};

use crate::account::Account;
use crate::model::MarginModel;
use crate::report::Report;

/// The backtest ledger: folds own fills, funding, and marks into per-instrument `PnL`, and samples
/// an equity series for drawdown/Sharpe. It owns realized-PnL accounting in full — the engine's
/// inventory view tracks position only, not cost basis or realized `PnL`.
#[derive(Default)]
pub struct Ledger {
    accounts: BTreeMap<AssetId, Account>,
    equity_series: Vec<(MonoInstant, f64)>,
    last_funding_hour: BTreeMap<AssetId, u64>,
    starting_collateral: f64,
    liquidated: bool,
}

impl Ledger {
    /// One funding hour in nanoseconds: funding accrues at most once per bucket.
    pub(crate) const HOUR_NS: u64 = 3_600_000_000_000;

    /// A fresh ledger with no starting collateral (PnL-only accounting).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A ledger seeded with `usd` starting collateral — the deposit against which cross-margin
    /// account value and the forced-liquidation check are measured.
    #[must_use]
    pub fn with_collateral(usd: f64) -> Self {
        Self {
            starting_collateral: usd,
            ..Self::default()
        }
    }

    /// Fold one own fill: signed average-cost accounting. Same-direction adds blend the entry;
    /// a reduction realizes `closed·(price−entry)·sign`; a flip across zero closes the whole
    /// position then opens the remainder at the fill price. `fee` is signed (positive = paid).
    pub fn on_fill(&mut self, asset: AssetId, side: Side, price: Pxx, qty: Qty, fee: f64) {
        self.accounts_mut()
            .entry(asset)
            .or_default()
            .on_fill(side, price, qty, fee);
    }

    /// Accrue funding once per funding hour (asset-ctx events arrive far more often than hourly,
    /// so accruing per event would massively over-count CARRY). Hourly on the oracle price.
    pub fn accrue_funding(&mut self, asset: AssetId, oracle: Pxx, funding: i64, now: MonoInstant) {
        let hour = now.nanos() / Self::HOUR_NS;
        if self.last_funding_hour_mut().insert(asset, hour) == Some(hour) {
            return;
        }
        self.accounts_mut()
            .entry(asset)
            .or_default()
            .accrue_funding(oracle, funding);
    }

    /// Update the mark used for unrealized `PnL` (from `FundingCtx`, per the engine's own mark).
    pub fn mark(&mut self, asset: AssetId, mark: Pxx) {
        self.accounts_mut().entry(asset).or_default().set_mark(mark);
    }

    /// Mark-to-market equity across all instruments: Σ realized + funding − fees + unrealized.
    pub fn equity(&self) -> f64 {
        self.accounts().values().map(Account::pnl).sum()
    }

    /// Cross-margin account value: starting collateral + mark-to-market equity (mark drives
    /// this, never oracle). The collateral the liquidation check measures against.
    #[must_use]
    pub fn account_value(&self) -> f64 {
        self.starting_collateral() + self.equity()
    }

    /// Total maintenance margin required across open positions (USD), each at its mark notional and
    /// tier-reduced max leverage (per `model`). The floor `account_value` may not cross.
    #[must_use]
    pub fn maintenance_margin(&self, model: &MarginModel) -> f64 {
        self.accounts()
            .iter()
            .filter_map(|(asset, a)| a.maintenance_margin(*asset, model))
            .sum()
    }

    /// Whether the account is in liquidation territory: `account_value < Σ maintenance_margin` while
    /// holding open positions. A flat account is never liquidatable.
    #[must_use]
    pub fn is_liquidatable(&self, model: &MarginModel) -> bool {
        let maintenance = self.maintenance_margin(model);
        maintenance > 0.0 && self.account_value() < maintenance
    }

    /// Whether a forced liquidation has occurred this run.
    #[must_use]
    pub fn liquidated(&self) -> bool {
        self.liquidated
    }

    fn liquidated_mut(&mut self) -> &mut bool {
        &mut self.liquidated
    }

    /// Force-liquidate: flatten every open position at its last mark (realizing the loss), marking
    /// the account liquidated. Returns `true` if anything was closed. The caller stops trading after
    /// — a liquidated backtest's downstream `PnL` is meaningless.
    pub fn liquidate(&mut self) -> bool {
        let closes = self
            .accounts()
            .iter()
            .filter_map(|(asset, a)| a.closing_order().map(|(side, mark, qty)| (*asset, side, mark, qty)))
            .collect::<Vec<(AssetId, Side, Pxx, Qty)>>();
        if closes.is_empty() {
            return false;
        }
        for (asset, side, mark, qty) in closes {
            self.on_fill(asset, side, mark, qty, 0.0);
        }
        *self.liquidated_mut() = true;
        true
    }

    /// The sampled equity series (monotonic time, mark-to-market equity) — for CSV export.
    #[must_use]
    pub fn equity_curve(&self) -> &[(MonoInstant, f64)] {
        &self.equity_series
    }

    /// Append the current equity to the series (sampled by the harness each event).
    pub fn sample_equity(&mut self, now: MonoInstant) {
        let equity = self.equity();
        self.equity_series_mut().push((now, equity));
    }

    /// Summarize into a [`Report`]. `placed` is the venue's order count (the fill-ratio
    /// denominator); `maker_rate` is the configured maker fee (for the unverified-sign caveat).
    pub fn report(&self, placed: u64, maker_rate: f64) -> Report {
        let per_asset = self.accounts().iter().map(|(asset, a)| a.report(*asset)).collect();
        Report::new(
            self.accounts().values().map(Account::realized).sum(),
            self.accounts().values().map(Account::unrealized).sum(),
            self.accounts().values().map(Account::fees).sum(),
            self.accounts().values().map(Account::funding).sum(),
            self.accounts().values().map(Account::fills).sum(),
            placed,
            maker_rate,
            self.equity_series(),
            per_asset,
            self.liquidated(),
        )
    }

    const fn accounts(&self) -> &BTreeMap<AssetId, Account> {
        &self.accounts
    }

    fn accounts_mut(&mut self) -> &mut BTreeMap<AssetId, Account> {
        &mut self.accounts
    }

    const fn equity_series(&self) -> &[(MonoInstant, f64)] {
        self.equity_series.as_slice()
    }

    fn equity_series_mut(&mut self) -> &mut Vec<(MonoInstant, f64)> {
        &mut self.equity_series
    }

    fn last_funding_hour_mut(&mut self) -> &mut BTreeMap<AssetId, u64> {
        &mut self.last_funding_hour
    }

    const fn starting_collateral(&self) -> f64 {
        self.starting_collateral
    }
}
