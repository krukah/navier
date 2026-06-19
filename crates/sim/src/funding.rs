//! Hourly funding accrual on the oracle price (RESEARCH §3.1, CLAUDE.md §5.5).

use base::{Price, SCALE_DECIMALS, SignedQty};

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
    pub fn accrue(position: SignedQty, oracle: Price, funding: i64) -> f64 {
        let scale = 10f64.powi(SCALE_DECIMALS as i32);
        let rate = funding as f64 / scale;
        let size = position.mantissa() as f64 / scale;
        -(size * oracle.as_f64() * rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Qty, Side};

    fn oracle(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn pos(side: Side, v: f64) -> SignedQty {
        SignedQty::new(side, Qty::from_mantissa((v * 1e8) as i64))
    }

    #[test]
    fn longs_pay_and_shorts_receive_when_rate_is_positive() {
        // F = +0.0000125/hr, oracle 100, 2.0 units. payment = 2·100·0.0000125 = 0.0025.
        let long = Funding::accrue(pos(Side::Bid, 2.0), oracle(100.0), 1_250);
        let short = Funding::accrue(pos(Side::Ask, 2.0), oracle(100.0), 1_250);
        assert!((long - (-0.0025)).abs() <= 1e-12); // long pays
        assert!((short - 0.0025).abs() <= 1e-12); // short receives
        assert!((Funding::accrue(SignedQty::zero(), oracle(100.0), 1_250)).abs() <= 1e-12);
    }

    #[test]
    fn sign_flips_with_a_negative_rate() {
        // F < 0 ⇒ shorts pay longs: a long now receives.
        assert!(Funding::accrue(pos(Side::Bid, 1.0), oracle(50.0), -2_000) > 0.0);
    }
}
