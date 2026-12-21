//! Conservative maker-fill model: FIFO-back queue, driven by recorded flow.

use base::{Exec, Pxx, Qty, Side};

use super::{FillModel, RestingLevel};

/// Fill state of one resting maker (`Alo`) order against the replayed public trade stream: a
/// **lower bound** on fill probability. With no L4 data we join the back of the queue at our price
/// and fill only once traded volume clears it (FIFO); real recorded flow reproduces adverse
/// selection. STP is out of scope: our own aggressing orders never appear on the public tape.
pub struct MakerFill {
    level: RestingLevel,
    queue_ahead: i64,
    remaining: i64,
}

impl MakerFill {
    /// A resting order on `side` at `price` for `size`, behind `queue_ahead` resting size.
    pub fn new(side: Side, price: Pxx, queue_ahead: Qty, size: Qty) -> Self {
        Self {
            level: RestingLevel::new(side, price),
            queue_ahead: queue_ahead.mantissa(),
            remaining: size.mantissa(),
        }
    }
}

impl FillModel for MakerFill {
    /// Volume first clears the queue ahead of us (FIFO); only the remainder fills us.
    fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty {
        if self.remaining == 0 || !self.level.reaches(aggressor, exec.price()) {
            return Qty::from_mantissa(0);
        }
        let executed = exec.qty().mantissa();
        let consumed = executed.min(self.queue_ahead);
        self.queue_ahead -= consumed;
        let newly = (executed - consumed).min(self.remaining);
        self.remaining -= newly;
        Qty::from_mantissa(newly)
    }

    fn remaining(&self) -> Qty {
        Qty::from_mantissa(self.remaining)
    }
}
