//! Optimistic taker-fill model: an upper bound.

use base::{Exec, Pxx, Qty, Side};

use super::{FillModel, RestingLevel};

/// An optimistic [`FillModel`] that fills the **entire** remaining order on the first trade that
/// reaches the level, ignoring queue position: the upper bound mirroring
/// [`MakerFill`](crate::MakerFill)'s lower bound. For bracketing `PnL` and stress scenarios,
/// **not** edge estimation: it fills for free.
pub struct TakerFill {
    level: RestingLevel,
    remaining: i64,
}

impl TakerFill {
    /// A resting order on `side` at `price` for `size`.
    #[must_use]
    pub fn new(side: Side, price: Pxx, size: Qty) -> Self {
        Self {
            level: RestingLevel::new(side, price),
            remaining: size.mantissa(),
        }
    }

    const fn level(&self) -> RestingLevel {
        self.level
    }

    const fn remaining_mantissa(&self) -> i64 {
        self.remaining
    }

    const fn remaining_mantissa_mut(&mut self) -> &mut i64 {
        &mut self.remaining
    }
}

impl FillModel for TakerFill {
    fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty {
        if self.remaining_mantissa() == 0 || !self.level().reaches(aggressor, exec.price()) {
            return Qty::from_mantissa(0);
        }
        let newly = std::mem::take(self.remaining_mantissa_mut()); // fill it all, regardless of traded size or queue
        Qty::from_mantissa(newly)
    }

    fn remaining(&self) -> Qty {
        Qty::from_mantissa(self.remaining_mantissa())
    }
}
