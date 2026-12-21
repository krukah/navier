//! The Hyperliquid funding context the snapshot carries.

use base::Pxx;

use crate::units::Units;

/// The read-only funding feature for one instrument; the carry math lives elsewhere. Mark and
/// oracle are never conflated: funding is **hourly on the oracle price**, `F > 0 ⇒ longs pay
/// shorts`. Mirrors the recorded `asset_ctx` fields, so live and research see the same values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Funding {
    funded: i64,
    marked: Pxx,
    oracle: Pxx,
}

impl Funding {
    /// The funding context from an asset-context update: `funding` is the hourly rate as a
    /// signed mantissa scaled by `10^SCALE_DECIMALS` (the recorded form).
    #[must_use]
    pub fn new(oracle: Pxx, marked: Pxx, funded: i64) -> Self {
        Self { funded, marked, oracle }
    }

    /// Oracle price — the funding basis (weighted CEX-spot median). **Not** the mark.
    #[must_use]
    pub fn oracle(&self) -> Pxx {
        self.oracle
    }

    /// Mark price — drives margin/liquidation/PnL; carried for hygiene, never the funding basis.
    #[must_use]
    pub fn mark(&self) -> Pxx {
        self.marked
    }

    /// Current hourly funding rate `F_now`, on the oracle price.
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.funded.units()
    }

    /// Whether longs pay shorts this hour (`F > 0`).
    #[must_use]
    pub fn longs_pay_shorts(&self) -> bool {
        self.funded() > 0
    }

    const fn funded(self) -> i64 {
        self.funded
    }
}
