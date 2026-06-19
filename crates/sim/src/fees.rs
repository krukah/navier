//! Maker/taker fee model (RESEARCH §3.1).

use base::{Exec, Notional};

/// Maker/taker fees as signed fractions of traded notional — sim PnL accounting, not the
/// order path, so `f64` is appropriate (CONVENTIONS §1 permits float off the order path).
///
/// Sign convention: **positive = fee paid, negative = rebate received**. The base maker fee
/// **sign is TODO-VERIFY** against the live HL schedule (RESEARCH §3.1, canon open items) —
/// it is injected here, never baked in, so a maker rebate is simply a negative `maker` rate.
#[derive(Clone, Copy, Debug)]
pub struct Fees {
    maker: f64,
    taker: f64,
}

impl Fees {
    /// Fees from signed maker/taker rates (fractions of notional; negative ⇒ rebate).
    pub fn new(maker: f64, taker: f64) -> Self {
        Self { maker, taker }
    }

    /// Fee for a maker fill of `exec` (negative ⇒ rebate received).
    pub fn maker_fee(&self, exec: Exec) -> f64 {
        self.fee(exec, self.maker)
    }

    /// Fee for a taker fill of `exec`.
    pub fn taker_fee(&self, exec: Exec) -> f64 {
        self.fee(exec, self.taker)
    }

    fn fee(&self, exec: Exec, rate: f64) -> f64 {
        Notional::of(exec.price(), exec.qty()).as_f64() * rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::{Price, Qty};

    fn exc(p: f64, s: f64) -> Exec {
        Exec::new(
            Price::from_mantissa((p * 1e8) as i64),
            Qty::from_mantissa((s * 1e8) as i64),
        )
    }

    #[test]
    fn maker_rebate_is_negative_taker_fee_is_positive() {
        // 2.0 bps maker rebate, 3.5 bps taker fee, on a $200 fill.
        let fees = Fees::new(-0.0002, 0.00035);
        assert!((fees.maker_fee(exc(100.0, 2.0)) - (-0.04)).abs() <= 1e-9); // 200 · −0.0002
        assert!((fees.taker_fee(exc(100.0, 2.0)) - 0.07).abs() <= 1e-9); // 200 · 0.00035
    }
}
