//! The maker-fill seam and its impls (RESEARCH §3, §3.1).

use base::{Exec, Pxx, Side};

mod maker;
mod taker;

pub use maker::*;
pub use taker::*;

/// One resting maker order's fill behavior against the replayed public trade stream — the
/// seam the simulator's fill modeling plugs into (RESEARCH §3). [`MakerFill`] (FIFO-back
/// queue, the conservative default) is one impl; an optimistic upper bound ([`TakerFill`])
/// or a future L4-aware model are drop-ins behind this trait, so the execution loop programs
/// against the model, not a fixed assumption.
///
/// Event-driven (`on_trade` per recorded print) rather than the batch `resolve` sketched in
/// RESEARCH §3 — driving fills from the actual trade tape is what reproduces adverse selection
/// for free (§3.1).
pub trait FillModel {
    /// Apply one public trade; return how much of the order newly fills.
    fn on_trade(&mut self, aggressor: Side, exec: Exec) -> base::Qty;

    /// Unfilled size remaining.
    fn remaining(&self) -> base::Qty;

    /// Whether the order is fully filled.
    fn is_filled(&self) -> bool {
        self.remaining().mantissa() == 0
    }
}

/// Whether a trade removes liquidity at or through a resting level on `side` at `price`: a
/// sell-aggressor trade at/below a resting bid, or a buy-aggressor at/above a resting ask. A
/// print *through* the level counts (RESEARCH §3.1). Shared by the fill-model impls.
pub(crate) fn reaches(side: Side, price: Pxx, aggressor: Side, traded: Pxx) -> bool {
    match side {
        Side::Bid => aggressor == Side::Ask && traded <= price,
        Side::Ask => aggressor == Side::Bid && traded >= price,
    }
}
