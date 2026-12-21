//! Flat maker/taker fee model.

use base::{Exec, Notional};

use super::FeeModel;

/// Flat maker/taker fees as signed fractions of traded notional, the default [`FeeModel`].
/// Positive = fee paid, negative = rebate received. The base maker fee sign is unverified against
/// the live HL schedule, so it is injected, never baked in: a rebate is a negative `maker` rate.
#[derive(Clone, Copy, Debug)]
pub struct Fees {
    maker: f64,
    taker: f64,
}

impl Fees {
    /// Fees from signed maker/taker rates (fractions of notional; negative ⇒ rebate).
    #[must_use]
    pub fn new(maker: f64, taker: f64) -> Self {
        Self { maker, taker }
    }

    fn fee(exec: Exec, rate: f64) -> f64 {
        Notional::of(exec.price(), exec.qty()).as_f64() * rate
    }

    const fn maker(self) -> f64 {
        self.maker
    }

    const fn taker(self) -> f64 {
        self.taker
    }
}

impl FeeModel for Fees {
    fn maker_fee(&self, exec: Exec) -> f64 {
        Self::fee(exec, self.maker())
    }

    fn taker_fee(&self, exec: Exec) -> f64 {
        Self::fee(exec, self.taker())
    }
}
