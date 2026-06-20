//! Backtest P&L accounting (RESEARCH §3): position, realized/unrealized PnL, fees, and funding,
//! per instrument. `f64` is appropriate here — this is accounting, off the order path (CONVENTIONS).

use std::collections::BTreeMap;

use base::{AssetId, MonoInstant, Notional, Price, Qty, SCALE_DECIMALS, Side, SignedQty};

use crate::funding::Funding;
use crate::report::{AssetReport, Report};

const HOUR_NS: u64 = 3_600_000_000_000;

fn scale() -> f64 {
    10f64.powi(SCALE_DECIMALS as i32)
}

/// One instrument's running book in the sim: signed position + average entry, plus the realized
/// PnL, fees, and funding accrued, and the last mark for unrealized.
struct Account {
    position: SignedQty,
    avg_entry: Price,
    mark: Option<Price>,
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
            avg_entry: Price::from_mantissa(0),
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
}

impl Ledger {
    /// A fresh ledger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Fold one own fill: signed average-cost accounting. Same-direction adds blend the entry;
    /// a reduction realizes `closed·(price−entry)·sign`; a flip across zero closes the whole
    /// position then opens the remainder at the fill price. `fee` is signed (positive = paid).
    pub fn on_fill(&mut self, asset: AssetId, side: Side, price: Price, qty: Qty, fee: f64) {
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
            account.avg_entry = Price::from_mantissa(blended as i64);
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
    pub fn accrue_funding(
        &mut self,
        asset: AssetId,
        oracle: Price,
        funding: i64,
        now: MonoInstant,
    ) {
        let hour = now.nanos() / HOUR_NS;
        if self.last_funding_hour.insert(asset, hour) == Some(hour) {
            return;
        }
        let account = self.accounts.entry(asset).or_default();
        account.funding += Funding::accrue(account.position, oracle, funding);
    }

    /// Update the mark used for unrealized PnL (from `FundingCtx`, per the engine's own mark).
    pub fn mark(&mut self, asset: AssetId, mark: Price) {
        self.accounts.entry(asset).or_default().mark = Some(mark);
    }

    /// Mark-to-market equity across all instruments: Σ realized + funding − fees + unrealized.
    pub fn equity(&self) -> f64 {
        self.accounts.values().map(Account::pnl).sum()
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
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    const BTC: AssetId = AssetId::new(0);

    #[test]
    fn a_partial_close_realizes_against_the_entry() {
        let mut l = Ledger::new();
        l.on_fill(BTC, Side::Bid, px(100.0), qty(4.0), 0.0); // long 4 @ 100
        l.on_fill(BTC, Side::Ask, px(110.0), qty(1.0), 0.0); // sell 1 @ 110
        let r = l.report(0, 0.0);
        assert!((r.realized - 10.0).abs() <= 1e-6); // 1·(110−100)
    }

    #[test]
    fn a_flip_across_zero_closes_then_reopens() {
        let mut l = Ledger::new();
        l.on_fill(BTC, Side::Bid, px(100.0), qty(2.0), 0.0); // long 2 @ 100
        l.on_fill(BTC, Side::Ask, px(110.0), qty(5.0), 0.0); // sell 5 → close 2, open short 3 @ 110
        let r = l.report(0, 0.0);
        assert!((r.realized - 20.0).abs() <= 1e-6); // closed 2·(110−100)
        // Now short 3 @ entry 110; mark at 110 ⇒ no unrealized.
        l.mark(BTC, px(110.0));
        assert!(l.equity().abs().is_finite());
        assert!((r.realized - 20.0).abs() <= 1e-6);
        // Confirm the new position is short 3.
        assert_eq!(r.per_asset[0].position, -3.0);
    }

    #[test]
    fn a_maker_rebate_raises_equity_a_fee_lowers_it() {
        let mut l = Ledger::new();
        l.on_fill(BTC, Side::Bid, px(100.0), qty(1.0), -0.02); // rebate
        assert!(l.equity() > 0.0); // −fees = −(−0.02) = +0.02
        let mut l2 = Ledger::new();
        l2.on_fill(BTC, Side::Bid, px(100.0), qty(1.0), 0.05); // fee
        assert!(l2.equity() < 0.0);
    }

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
}
