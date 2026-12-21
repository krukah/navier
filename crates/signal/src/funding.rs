//! The Hyperliquid funding context the snapshot carries (SIGNALS §7).

use base::{Pxx, SCALE_DECIMALS};

/// The read-only funding feature for one instrument (SIGNALS §7). Carries what the snapshot
/// _holds_; the carry math itself is CARRY's (FUNDING_CARRY.md). Mark and oracle are kept
/// distinct and never conflated (HYPERLIQUID §8): funding is **hourly on the oracle price**,
/// `F > 0 ⇒ longs pay shorts`. Mirrors the recorded `asset_ctx` fields, so the live feature
/// and the Python research view are the same values.
///
/// `F_realized` / `F_pred` (the within-hour realized average and the forecast) and
/// `next_funding` (ms to the UTC hour, a wall-clock edge value) are deferred — `F_pred` is a
/// research model and `next_funding` is stamped at the edge, not in the substrate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Funding {
    funded: i64,
    marked: Pxx,
    oracle: Pxx,
}

impl Funding {
    /// The funding context from an asset-context update: `funding` is the hourly rate as a
    /// signed mantissa scaled by `10^SCALE_DECIMALS` (the recorded form).
    pub fn new(oracle: Pxx, marked: Pxx, funded: i64) -> Self {
        Self {
            oracle,
            marked,
            funded,
        }
    }

    /// Oracle price — the funding basis (weighted CEX-spot median). **Not** the mark.
    pub fn oracle(&self) -> Pxx {
        self.oracle
    }

    /// Mark price — drives margin/liquidation/PnL; carried for hygiene, never the funding basis.
    pub fn mark(&self) -> Pxx {
        self.marked
    }

    /// Current hourly funding rate `F_now`, on the oracle price (SIGNALS §7).
    pub fn rate(&self) -> f64 {
        self.funded as f64 / 10f64.powi(SCALE_DECIMALS as i32)
    }

    /// Whether longs pay shorts this hour (`F > 0`).
    pub fn longs_pay_shorts(&self) -> bool {
        self.funded > 0
    }
}
