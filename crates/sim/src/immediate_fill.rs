//! Optimistic immediate-fill model — an upper bound (RESEARCH §3.1).

use base::{Exec, Price, Qty, Side};

use crate::fill_model::{FillModel, reaches};

/// An optimistic [`FillModel`] that fills the **entire** remaining order on the first trade
/// that reaches the level, ignoring queue position — the **upper bound** on fill probability,
/// the mirror of [`MakerFill`](crate::MakerFill)'s conservative FIFO-back lower bound. Useful
/// for bracketing PnL and stress scenarios; **not** for edge estimation (it fills for free,
/// the backtest lie §3.1 warns against). It exists to demonstrate the [`FillModel`] seam: an
/// alternate model drops in with no change to the execution loop.
pub struct ImmediateFill {
    side: Side,
    price: Price,
    remaining: i64,
}

impl ImmediateFill {
    /// A resting order on `side` at `price` for `size`.
    pub fn new(side: Side, price: Price, size: Qty) -> Self {
        Self {
            side,
            price,
            remaining: size.mantissa(),
        }
    }
}

impl FillModel for ImmediateFill {
    fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty {
        if self.remaining == 0 || !reaches(self.side, self.price, aggressor, exec.price()) {
            return Qty::from_mantissa(0);
        }
        let newly = self.remaining; // fill it all, regardless of traded size or queue
        self.remaining = 0;
        Qty::from_mantissa(newly)
    }

    fn remaining(&self) -> Qty {
        Qty::from_mantissa(self.remaining)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(v: f64) -> Price {
        Price::from_mantissa((v * 1e8) as i64)
    }

    fn qty(v: f64) -> Qty {
        Qty::from_mantissa((v * 1e8) as i64)
    }

    #[test]
    fn fills_the_whole_order_on_the_first_reaching_trade() {
        let mut order = ImmediateFill::new(Side::Bid, px(100.0), qty(3.0));
        // A tiny sell of 0.1 at our bid fills the entire 3.0 (optimistic — ignores queue/size).
        assert_eq!(
            order.on_trade(Side::Ask, Exec::new(px(100.0), qty(0.1))),
            qty(3.0)
        );
        assert!(order.is_filled());
    }

    #[test]
    fn ignores_trades_that_do_not_reach() {
        let mut order = ImmediateFill::new(Side::Bid, px(100.0), qty(1.0));
        assert_eq!(
            order.on_trade(Side::Bid, Exec::new(px(100.0), qty(5.0))),
            qty(0.0)
        ); // wrong side
        assert_eq!(
            order.on_trade(Side::Ask, Exec::new(px(101.0), qty(5.0))),
            qty(0.0)
        ); // above bid
        assert!(!order.is_filled());
    }
}
