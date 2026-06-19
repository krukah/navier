//! Conservative maker-fill model: FIFO-back queue, driven by recorded flow (RESEARCH §3.1).

use base::{Exec, Price, Qty, Side};

/// Tracks the fill state of one resting maker (`Alo`) order against the replayed public
/// trade stream (RESEARCH §3.1). The model is deliberately a **lower bound** on fill
/// probability: with no L4 queue data, we assume we join the **back** of the queue at our
/// price (`queue_ahead = resting size at submit`) and fill only after enough volume executes
/// through our level to clear that queue (FIFO). Because fills are driven by the actual
/// recorded trades, adverse selection is reproduced for free — we get hit exactly when real
/// flow arrives.
///
/// STP (expire-maker) is out of scope here: this consumes the *public* trade tape, so our own
/// aggressing orders never appear. When the engine/OMS wiring replays our own actions, an
/// aggressor matching our resting order must cancel it (no fill) — the integration's job.
pub struct MakerFill {
    side: Side,
    price: Price,
    queue_ahead: i64,
    remaining: i64,
}

impl MakerFill {
    /// A resting order on `side` at `price`, joining the back of a queue of `queue_ahead`
    /// resting size (the L2 size at our price at submit time), for `size`.
    pub fn new(side: Side, price: Price, queue_ahead: Qty, size: Qty) -> Self {
        Self {
            side,
            price,
            queue_ahead: queue_ahead.mantissa(),
            remaining: size.mantissa(),
        }
    }

    /// Whether `trade` removes liquidity at or through our resting level: a sell-aggressor
    /// trade at/below a resting bid, or a buy-aggressor trade at/above a resting ask. A print
    /// *through* our price means our level was reached, so it counts (RESEARCH §3.1).
    fn reaches(&self, aggressor: Side, px: Price) -> bool {
        match self.side {
            Side::Bid => aggressor == Side::Ask && px <= self.price,
            Side::Ask => aggressor == Side::Bid && px >= self.price,
        }
    }

    /// Apply one public trade; returns how much of our order newly fills. Volume first clears
    /// the queue ahead of us (FIFO), and only the remainder fills us.
    pub fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty {
        if self.remaining == 0 || !self.reaches(aggressor, exec.price()) {
            return Qty::from_mantissa(0);
        }
        let executed = exec.qty().mantissa();
        let consumed = executed.min(self.queue_ahead);
        self.queue_ahead -= consumed;
        let newly = (executed - consumed).min(self.remaining);
        self.remaining -= newly;
        Qty::from_mantissa(newly)
    }

    /// Unfilled size remaining.
    pub fn remaining(&self) -> Qty {
        Qty::from_mantissa(self.remaining)
    }

    /// Whether the order is fully filled.
    pub fn is_filled(&self) -> bool {
        self.remaining == 0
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

    fn exc(p: f64, s: f64) -> Exec {
        Exec::new(px(p), qty(s))
    }

    #[test]
    fn fills_only_after_the_queue_ahead_clears() {
        // Resting bid at 100, 5.0 ahead of us, our size 3.0.
        let mut order = MakerFill::new(Side::Bid, px(100.0), qty(5.0), qty(3.0));

        // A sell of 4.0 into the bid clears 4.0 of the queue — no fill for us yet.
        assert_eq!(order.on_trade(Side::Ask, exc(100.0, 4.0)), qty(0.0));
        // Next sell of 3.0: clears the last 1.0 of queue, fills 2.0 of our 3.0.
        assert_eq!(order.on_trade(Side::Ask, exc(100.0, 3.0)), qty(2.0));
        assert_eq!(order.remaining(), qty(1.0));
        // A final sell fills the rest; surplus volume is not over-filled.
        assert_eq!(order.on_trade(Side::Ask, exc(99.5, 5.0)), qty(1.0));
        assert!(order.is_filled());
    }

    #[test]
    fn ignores_trades_that_do_not_reach_the_level() {
        let mut bid = MakerFill::new(Side::Bid, px(100.0), qty(0.0), qty(2.0));
        // Buy aggressor (wrong side for a resting bid) → no fill.
        assert_eq!(bid.on_trade(Side::Bid, exc(100.0, 5.0)), qty(0.0));
        // Sell printing above our bid never reached us → no fill.
        assert_eq!(bid.on_trade(Side::Ask, exc(101.0, 5.0)), qty(0.0));
        // Sell at our price with no queue ahead fills immediately.
        assert_eq!(bid.on_trade(Side::Ask, exc(100.0, 2.0)), qty(2.0));
        assert!(bid.is_filled());
    }

    #[test]
    fn resting_ask_fills_on_buy_aggressors_at_or_above() {
        let mut ask = MakerFill::new(Side::Ask, px(100.0), qty(0.0), qty(1.0));
        assert_eq!(ask.on_trade(Side::Bid, exc(100.5, 1.0)), qty(1.0)); // buy through → fills
        assert!(ask.is_filled());
    }
}
