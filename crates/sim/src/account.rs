//! One instrument's running P&L book inside the [`Ledger`](crate::Ledger).

use base::{AssetId, Notional, Pxx, Qty, Side, SignedQty};

use crate::model::{Funding, MarginModel};
use crate::report::AssetReport;

/// One instrument's running book in the sim: signed position + average entry, plus the realized
/// `PnL`, fees, and funding accrued, and the last mark for unrealized.
pub(crate) struct Account {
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
    pub(crate) fn realized(&self) -> f64 {
        self.realized
    }

    pub(crate) fn fees(&self) -> f64 {
        self.fees
    }

    pub(crate) fn funding(&self) -> f64 {
        self.funding
    }

    pub(crate) fn fills(&self) -> u64 {
        self.fills
    }

    /// Unrealized `PnL` at the last mark: `position · (mark − avg_entry)` (0 while flat or unmarked).
    pub(crate) fn unrealized(&self) -> f64 {
        match self.mark {
            Some(mark) if self.position.mantissa() != 0 => {
                self.position.as_f64() * (mark.as_f64() - self.avg_entry.as_f64())
            }
            _ => 0.0,
        }
    }

    /// Total `PnL`: realized + funding − fees + unrealized.
    pub(crate) fn pnl(&self) -> f64 {
        self.realized + self.funding - self.fees + self.unrealized()
    }

    /// Fold one own fill with signed average-cost accounting (see [`Ledger::on_fill`](crate::Ledger::on_fill)).
    pub(crate) fn on_fill(&mut self, side: Side, price: Pxx, qty: Qty, fee: f64) {
        let signed = if side.is_buy() { qty.mantissa() } else { -qty.mantissa() };
        let pos = self.position.mantissa();
        let reducing = pos != 0 && (pos > 0) != (signed > 0);
        if reducing {
            let closed = Qty::from_mantissa(signed.abs().min(pos.abs())).as_f64();
            let dir = if pos > 0 { 1.0 } else { -1.0 };
            self.realized += closed * (price.as_f64() - self.avg_entry.as_f64()) * dir;
        }
        if pos == 0 || (pos > 0) == (signed > 0) {
            // Opening or adding to the same side: weighted-average the entry (in mantissa space).
            let denom = i128::from(pos.unsigned_abs() + signed.unsigned_abs());
            let blended = (i128::from(pos.unsigned_abs()) * i128::from(self.avg_entry.mantissa())
                + i128::from(signed.unsigned_abs()) * i128::from(price.mantissa()))
                / denom;
            let blended = i64::try_from(blended).expect("a weighted mean of two i64 prices fits i64");
            self.avg_entry = Pxx::from_mantissa(blended);
        } else if signed.unsigned_abs() > pos.unsigned_abs() {
            // Flip: the part beyond the old position opens fresh at the fill price.
            self.avg_entry = price;
        }
        self.position = SignedQty::from_mantissa(pos + signed);
        self.fees += fee;
        self.fills += 1;
        self.volume += Notional::of(price, qty).as_f64();
        self.max_abs_pos = self.max_abs_pos.max(self.position.mantissa().abs());
    }

    /// Accrue one funding hour at hourly rate `funding` on `oracle`.
    pub(crate) fn accrue_funding(&mut self, oracle: Pxx, funding: i64) {
        self.funding += Funding::accrue(self.position, oracle, funding);
    }

    /// Update the mark used for unrealized `PnL`.
    pub(crate) fn set_mark(&mut self, mark: Pxx) {
        self.mark = Some(mark);
    }

    /// Maintenance margin (USD) on the open position at its mark notional; `0` when flat or unmarked.
    pub(crate) fn maintenance_margin(&self, asset: AssetId, model: &MarginModel) -> f64 {
        match self.mark {
            Some(mark) if self.position.mantissa() != 0 => {
                model.maintenance_margin(asset, self.position.as_f64() * mark.as_f64())
            }
            _ => 0.0,
        }
    }

    /// The order that flattens the open position at its last mark, if any.
    pub(crate) fn closing_order(&self) -> Option<(Side, Pxx, Qty)> {
        let mark = self.mark?;
        let pos = self.position.mantissa();
        let side = if pos > 0 { Side::Ask } else { Side::Bid };
        (pos != 0).then(|| (side, mark, self.position.magnitude()))
    }

    /// This account's per-instrument attribution.
    pub(crate) fn report(&self, asset: AssetId) -> AssetReport {
        AssetReport::new(
            asset,
            self.position.as_f64(),
            Qty::from_mantissa(self.max_abs_pos).as_f64(),
            self.realized,
            self.fees,
            self.funding,
            self.fills,
        )
    }
}
