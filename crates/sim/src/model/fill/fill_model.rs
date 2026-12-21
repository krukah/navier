use base::{Exec, Qty, Side};

/// One resting maker order's fill behavior against the replayed public trade stream, the seam
/// the sim's fill modeling plugs into. [`MakerFill`](crate::MakerFill) (FIFO-back, conservative)
/// is the default; [`TakerFill`](crate::TakerFill) (optimistic) or an L4-aware model drop in.
/// Event-driven per recorded print: driving fills from the real tape reproduces adverse selection.
pub trait FillModel {
    /// Apply one public trade; return how much of the order newly fills.
    fn on_trade(&mut self, aggressor: Side, exec: Exec) -> Qty;

    /// Unfilled size remaining.
    fn remaining(&self) -> Qty;

    /// Whether the order is fully filled.
    fn is_filled(&self) -> bool {
        self.remaining().mantissa() == 0
    }
}
