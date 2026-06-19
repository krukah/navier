//! The Hyperliquid funding context the snapshot carries (SIGNALS §7).

use base::{Price, SCALE_DECIMALS};

/// The read-only funding feature for one instrument (SIGNALS §7). Carries what the snapshot
/// _holds_; the carry math itself is CARRY's (FUNDING_CARRY.md). Mark and oracle are kept
/// distinct and never conflated (CLAUDE.md §5.5): funding is **hourly on the oracle price**,
/// `F > 0 ⇒ longs pay shorts`. Mirrors the recorded `asset_ctx` fields, so the live feature
/// and the Python research view are the same values.
///
/// `F_realized` / `F_pred` (the within-hour realized average and the forecast) and
/// `next_funding` (ms to the UTC hour, a wall-clock edge value) are deferred — `F_pred` is a
/// research model and `next_funding` is stamped at the edge, not in the substrate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FundingCtx {
    oracle: Price,
    mark: Price,
    funding: i64,
}

impl FundingCtx {
    /// The funding context from an asset-context update: `funding` is the hourly rate as a
    /// signed mantissa scaled by `10^SCALE_DECIMALS` (the recorded form).
    pub fn new(oracle: Price, mark: Price, funding: i64) -> Self {
        Self {
            oracle,
            mark,
            funding,
        }
    }

    /// Oracle price — the funding basis (weighted CEX-spot median). **Not** the mark.
    pub fn oracle(&self) -> Price {
        self.oracle
    }

    /// Mark price — drives margin/liquidation/PnL; carried for hygiene, never the funding basis.
    pub fn mark(&self) -> Price {
        self.mark
    }

    /// Current hourly funding rate `F_now`, on the oracle price (SIGNALS §7).
    pub fn rate(&self) -> f64 {
        self.funding as f64 / 10f64.powi(SCALE_DECIMALS as i32)
    }

    /// Whether longs pay shorts this hour (`F > 0`).
    pub fn longs_pay_shorts(&self) -> bool {
        self.funding > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    #[test]
    fn carries_oracle_mark_and_hourly_rate() {
        // The reference fixture's asset-ctx: oracle 100.25, mark 100.30, +0.0000125/hr.
        let ctx = FundingCtx::new(px(100.25), px(100.30), 1_250);
        assert_eq!(ctx.oracle(), px(100.25));
        assert_eq!(ctx.mark(), px(100.30));
        assert!((ctx.rate() - 0.0000125).abs() <= 1e-12);
        assert!(ctx.longs_pay_shorts());
    }

    #[test]
    fn negative_rate_means_shorts_pay_longs() {
        let ctx = FundingCtx::new(px(50.0), px(50.0), -2_000);
        assert!(!ctx.longs_pay_shorts());
        assert!((ctx.rate() + 0.00002).abs() <= 1e-12);
    }
}
