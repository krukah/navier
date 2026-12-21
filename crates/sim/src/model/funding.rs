//! Hourly funding accrual on the oracle price.

use base::{Pxx, SignedQty};

use crate::float::Float;

/// Funding accrual. HL funding is **hourly on the oracle price** (never mark): each funding
/// hour a position owes `payment = size · oracle_px · F`, where `F > 0 ⇒ longs pay shorts`.
/// CARRY's entire edge lives in this term. Stateless: `F` comes per accrual from the recorded
/// `asset_ctx`, already clamped and capped upstream.
pub struct Funding;

impl Funding {
    /// The cashflow to our account for holding `position` across one funding hour at hourly
    /// rate `funding` (signed mantissa scaled by `10^SCALE_DECIMALS`) on `oracle`. **Negative
    /// ⇒ we paid** (a long pays when `F > 0`); positive ⇒ we received.
    #[must_use]
    pub fn accrue(position: SignedQty, oracle: Pxx, funding: i64) -> f64 {
        -(position.as_f64() * oracle.as_f64() * Float::rate(funding))
    }
}
