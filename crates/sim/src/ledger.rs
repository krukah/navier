//! Backtest P&L accounting (RESEARCH §3): position, realized/unrealized PnL, fees, and funding,
//! per instrument. `f64` is appropriate here — this is accounting, off the order path (CONVENTIONS).

use std::collections::BTreeMap;

use base::{AssetId, MonoInstant, Notional, Pxx, Qty, SCALE_DECIMALS, Side, SignedQty};

use crate::model::{Funding, MarginModel};
use crate::report::{AssetReport, Report};

const HOUR_NS: u64 = 3_600_000_000_000;

fn scale() -> f64 {
    10f64.powi(SCALE_DECIMALS as i32)
}

/// One instrument's running book in the sim: signed position + average entry, plus the realized
/// PnL, fees, and funding accrued, and the last mark for unrealized.
struct Account {
    position: SignedQty,
    avg_entry: Pxx,
    mark: Option<Pxx>,
    realized: f64,
    fees: f64,
    funding: f64,
    fills: u64,
    volume: f64,
    max_abs_pos: i64,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            position: SignedQty::zero(),
            avg_entry: Pxx::from_mantissa(0),
            mark: None,
            realized: 0.0,
            fees: 0.0,
            funding: 0.0,
            fills: 0,
            volume: 0.0,
            max_abs_pos: 0,
        }
    }
}

impl Account {
    /// Unrealized PnL at the last mark: `position · (mark − avg_entry)` (0 while flat or unmarked).
    fn unrealized(&self) -> f64 {
        match self.mark {
            Some(mark) if self.position.mantissa() != 0 => {
                let units = self.position.mantissa() as f64 / scale();
                units * (mark.as_f64() - self.avg_entry.as_f64())
            }
            _ => 0.0,
        }
    }

    /// Total PnL: realized + funding − fees + unrealized.
    fn pnl(&self) -> f64 {
        self.realized + self.funding - self.fees + self.unrealized()
    }
}

/// The backtest ledger: folds own fills, funding, and marks into per-instrument PnL, and samples
/// an equity series for drawdown/Sharpe. It owns realized-PnL accounting in full — the engine's
/// inventory view tracks position only, not cost basis or realized PnL.
#[derive(Default)]
pub struct Ledger {
    accounts: BTreeMap<AssetId, Account>,
    equity_series: Vec<(MonoInstant, f64)>,
    last_funding_hour: BTreeMap<AssetId, u64>,
    starting_collateral: f64,
    liquidated: bool,
}

impl Ledger {
    /// A fresh ledger with no starting collateral (PnL-only accounting).
    pub fn new() -> Self {
        Self::default()
    }

    /// A ledger seeded with `usd` starting collateral — the deposit against which cross-margin
    /// account value and the forced-liquidation check are measured.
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
        let account = self.accounts.entry(asset).or_default();
        let signed = if side.is_buy() {
            qty.mantissa()
        } else {
            -qty.mantissa()
        };
        let pos = account.position.mantissa();
        let reducing = pos != 0 && (pos > 0) != (signed > 0);
        if reducing {
            let closed = signed.unsigned_abs().min(pos.unsigned_abs()) as f64 / scale();
            let dir = if pos > 0 { 1.0 } else { -1.0 };
            account.realized += closed * (price.as_f64() - account.avg_entry.as_f64()) * dir;
        }
        if pos == 0 || (pos > 0) == (signed > 0) {
            // Opening or adding to the same side: weighted-average the entry (in mantissa space).
            let denom = (pos.unsigned_abs() + signed.unsigned_abs()) as i128;
            let blended = (pos.unsigned_abs() as i128 * account.avg_entry.mantissa() as i128
                + signed.unsigned_abs() as i128 * price.mantissa() as i128)
                / denom;
            account.avg_entry = Pxx::from_mantissa(blended as i64);
        } else if signed.unsigned_abs() > pos.unsigned_abs() {
            // Flip: the part beyond the old position opens fresh at the fill price.
            account.avg_entry = price;
        } // else pure reduction: entry unchanged.
        account.position = SignedQty::from_mantissa(pos + signed);
        account.fees += fee;
        account.fills += 1;
        account.volume += Notional::of(price, qty).as_f64();
        account.max_abs_pos = account.max_abs_pos.max(account.position.mantissa().abs());
    }

    /// Accrue funding once per funding hour (asset-ctx events arrive far more often than hourly,
    /// so accruing per event would massively over-count CARRY). Hourly on the oracle price.
    pub fn accrue_funding(&mut self, asset: AssetId, oracle: Pxx, funding: i64, now: MonoInstant) {
        let hour = now.nanos() / HOUR_NS;
        if self.last_funding_hour.insert(asset, hour) == Some(hour) {
            return;
        }
        let account = self.accounts.entry(asset).or_default();
        account.funding += Funding::accrue(account.position, oracle, funding);
    }

    /// Update the mark used for unrealized PnL (from `FundingCtx`, per the engine's own mark).
    pub fn mark(&mut self, asset: AssetId, mark: Pxx) {
        self.accounts.entry(asset).or_default().mark = Some(mark);
    }

    /// Mark-to-market equity across all instruments: Σ realized + funding − fees + unrealized.
    pub fn equity(&self) -> f64 {
        self.accounts.values().map(Account::pnl).sum()
    }

    /// Cross-margin account value: starting collateral + mark-to-market equity (CONVENTIONS §5.5,
    /// mark drives this — never oracle). The collateral the liquidation check measures against.
    pub fn account_value(&self) -> f64 {
        self.starting_collateral + self.equity()
    }

    /// Total maintenance margin required across open positions (USD), each at its mark notional and
    /// tier-reduced max leverage (per `model`). The floor `account_value` may not cross.
    pub fn maintenance_margin(&self, model: &MarginModel) -> f64 {
        self.accounts
            .iter()
            .filter_map(|(asset, a)| {
                let mark = a.mark?;
                let units = a.position.mantissa() as f64 / scale();
                (units != 0.0).then(|| model.maintenance_margin(*asset, units * mark.as_f64()))
            })
            .sum()
    }

    /// Whether the account is in liquidation territory: `account_value < Σ maintenance_margin` while
    /// holding open positions (HYPERLIQUID.md §12.4). A flat account is never liquidatable.
    pub fn is_liquidatable(&self, model: &MarginModel) -> bool {
        let maintenance = self.maintenance_margin(model);
        maintenance > 0.0 && self.account_value() < maintenance
    }

    /// Whether a forced liquidation has occurred this run.
    pub fn liquidated(&self) -> bool {
        self.liquidated
    }

    /// Force-liquidate: flatten every open position at its last mark (realizing the loss), marking
    /// the account liquidated. Returns `true` if anything was closed. The caller stops trading after
    /// — a liquidated backtest's downstream PnL is meaningless.
    pub fn liquidate(&mut self) -> bool {
        let closes: Vec<(AssetId, Side, Pxx, Qty)> = self
            .accounts
            .iter()
            .filter_map(|(asset, a)| {
                let mark = a.mark?;
                let pos = a.position.mantissa();
                let side = if pos > 0 { Side::Ask } else { Side::Bid };
                (pos != 0).then(|| {
                    (
                        *asset,
                        side,
                        mark,
                        Qty::from_mantissa(pos.unsigned_abs() as i64),
                    )
                })
            })
            .collect();
        if closes.is_empty() {
            return false;
        }
        for (asset, side, mark, qty) in closes {
            self.on_fill(asset, side, mark, qty, 0.0);
        }
        self.liquidated = true;
        true
    }

    /// The sampled equity series (monotonic time, mark-to-market equity) — for CSV export.
    pub fn equity_curve(&self) -> &[(MonoInstant, f64)] {
        &self.equity_series
    }

    /// Append the current equity to the series (sampled by the harness each event).
    pub fn sample_equity(&mut self, now: MonoInstant) {
        let equity = self.equity();
        self.equity_series.push((now, equity));
    }

    /// Summarize into a [`Report`]. `placed` is the venue's order count (the fill-ratio
    /// denominator); `maker_rate` is the configured maker fee (for the TODO-VERIFY caveat line).
    pub fn report(&self, placed: u64, maker_rate: f64) -> Report {
        let per_asset = self
            .accounts
            .iter()
            .map(|(asset, a)| AssetReport {
                asset: *asset,
                position: a.position.mantissa() as f64 / scale(),
                max_abs_position: a.max_abs_pos as f64 / scale(),
                realized: a.realized,
                fees: a.fees,
                funding: a.funding,
                fills: a.fills,
            })
            .collect();
        Report::new(
            self.accounts.values().map(|a| a.realized).sum(),
            self.accounts.values().map(Account::unrealized).sum(),
            self.accounts.values().map(|a| a.fees).sum(),
            self.accounts.values().map(|a| a.funding).sum(),
            self.accounts.values().map(|a| a.fills).sum(),
            placed,
            maker_rate,
            &self.equity_series,
            per_asset,
            self.liquidated,
        )
    }
}

// kept inline: exercises private HOUR_NS
#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Pxx {
        Pxx::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    const BTC: AssetId = AssetId::new(0);

    #[test]
    fn funding_accrues_once_per_hour_not_per_event() {
        let mut l = Ledger::new();
        l.on_fill(BTC, Side::Bid, px(100.0), qty(10.0), 0.0); // long 10
        // Two ctxs in the same hour bucket ⇒ a single accrual.
        l.accrue_funding(BTC, px(100.0), 1_250, MonoInstant::new(1_000));
        l.accrue_funding(BTC, px(100.0), 1_250, MonoInstant::new(2_000));
        let once = l.report(0, 0.0).funding;
        // A third ctx in the next hour ⇒ a second accrual.
        l.accrue_funding(BTC, px(100.0), 1_250, MonoInstant::new(HOUR_NS + 5));
        let twice = l.report(0, 0.0).funding;
        assert!((twice - 2.0 * once).abs() <= 1e-9);
        assert!(once < 0.0); // long pays when F > 0
    }

    fn model() -> MarginModel {
        use base::{Instrument, Universe};
        MarginModel::new(&Universe::new(vec![
            Instrument::builder(BTC, "BTC")
                .sz_decimals(5)
                .max_leverage(50)
                .build(),
        ]))
    }

    #[test]
    fn liquidates_when_mark_blows_through_the_floor() {
        // Long 1 BTC @ 100k on $2500 collateral (≈40x). MMF(50)=0.01 → maintenance = 0.01·notional.
        let mut l = Ledger::with_collateral(2_500.0);
        l.on_fill(BTC, Side::Bid, px(100_000.0), qty(1.0), 0.0);
        l.mark(BTC, px(100_000.0));
        // Healthy at entry: account_value 2500 ≫ maintenance 1000.
        assert!(!l.is_liquidatable(&model()));
        // Mark drops 3% → uPnL −3000, account_value −500 < maintenance (0.01·97k≈970): liquidatable.
        l.mark(BTC, px(97_000.0));
        assert!(l.is_liquidatable(&model()));
        assert!(l.liquidate());
        assert!(l.liquidated());
        // Flattened: no open position, loss realized, nothing left to liquidate.
        assert_eq!(l.report(0, 0.0).per_asset[0].position, 0.0);
        assert!(!l.liquidate());
    }

    #[test]
    fn flat_account_is_never_liquidatable() {
        let l = Ledger::with_collateral(1.0);
        assert!(!l.is_liquidatable(&model()));
    }
}
