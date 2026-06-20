//! Maker/taker fee model (RESEARCH §3.1).

use base::{Exec, Notional};

use crate::model::FeeModel;

/// Flat maker/taker fees as signed fractions of traded notional — the default [`FeeModel`]
/// (RESEARCH §3.1). Sign convention: **positive = fee paid, negative = rebate received**. The
/// base maker fee **sign is TODO-VERIFY** against the live HL schedule (canon open items) —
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

    fn fee(&self, exec: Exec, rate: f64) -> f64 {
        Notional::of(exec.price(), exec.qty()).as_f64() * rate
    }
}

impl FeeModel for Fees {
    fn maker_fee(&self, exec: Exec) -> f64 {
        self.fee(exec, self.maker)
    }

    fn taker_fee(&self, exec: Exec) -> f64 {
        self.fee(exec, self.taker)
    }
}
