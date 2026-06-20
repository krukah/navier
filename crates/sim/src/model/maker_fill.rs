//! Conservative maker-fill model: FIFO-back queue, driven by recorded flow (RESEARCH §3.1).

use base::{Exec, Pxx, Qty, Side};

use crate::model::{FillModel, reaches};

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
    price: Pxx,
    queue_ahead: i64,
    remaining: i64,
}

impl MakerFill {
    /// A resting order on `side` at `price`, joining the back of a queue of `queue_ahead`
    /// resting size (the L2 size at our price at submit time), for `size`.
    pub fn new(side: Side, price: Pxx, queue_ahead: Qty, size: Qty) -> Self {
        Self {
            side,
            price,
            queue_ahead: queue_ahead.mantissa(),
            remaining: size.mantissa(),
        }
    }
}

impl FillModel for MakerFill {
    /// Apply one public trade; returns how much of our order newly fills. Volume first clears
    /// the queue ahead of us (FIFO), and only the remainder fills us.
    fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty {
        if self.remaining == 0 || !reaches(self.side, self.price, aggressor, exec.price()) {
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
    fn remaining(&self) -> Qty {
        Qty::from_mantissa(self.remaining)
    }
}
