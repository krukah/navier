//! Hourly funding accrual on the oracle price (RESEARCH §3.1, HYPERLIQUID §8).

use base::{Pxx, SCALE_DECIMALS, SignedQty};

/// Funding accrual. HL funding is **hourly on the oracle price** (never mark): each funding
/// hour a position owes `payment = size · oracle_px · F`, where `F > 0 ⇒ longs pay shorts`.
/// CARRY's entire edge lives in this term, so the accrual must be exact (RESEARCH §3.1).
///
/// Stateless — the rate `F` is supplied per accrual from the recorded `asset_ctx`; the clamp
/// and cap that *form* `F` are applied upstream at normalization, never re-derived here.
pub struct Funding;

impl Funding {
    /// The cashflow to our account for holding `position` across one funding hour at hourly
    /// rate `funding` (signed mantissa scaled by `10^SCALE_DECIMALS`) on `oracle`. **Negative
    /// ⇒ we paid** (a long pays when `F > 0`); positive ⇒ we received.
    pub fn accrue(position: SignedQty, oracle: Pxx, funding: i64) -> f64 {
        let scale = 10f64.powi(SCALE_DECIMALS as i32);
        let rate = funding as f64 / scale;
        let size = position.mantissa() as f64 / scale;
        -(size * oracle.as_f64() * rate)
    }
}
