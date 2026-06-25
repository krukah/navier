use base::{Pxx, Qty, Side};

use crate::model::FillModel;
use crate::model::ImmediateFill;
use crate::model::MakerFill;

/// Which fill model the venue builds for each placed order: the conservative FIFO-back
/// [`MakerFill`](crate::MakerFill) lower bound, or the optimistic [`ImmediateFill`](crate::ImmediateFill)
/// upper bound — the bracket on fill probability (RESEARCH §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FillKind {
    /// FIFO-back maker queue — the conservative lower bound (default).
    #[default]
    Maker,
    /// Fills the whole order on the first reaching trade — the optimistic upper bound.
    Immediate,
}

impl FillKind {
    /// Build a fresh per-order fill model. `queue_ahead` is the resting size ahead of us at
    /// submit (ignored by [`ImmediateFill`](crate::ImmediateFill)).
    pub(crate) fn build(
        self,
        side: Side,
        price: Pxx,
        queue_ahead: Qty,
        size: Qty,
    ) -> Box<dyn FillModel> {
        match self {
            FillKind::Maker => Box::new(MakerFill::new(side, price, queue_ahead, size)),
            FillKind::Immediate => Box::new(ImmediateFill::new(side, price, size)),
        }
    }
}
