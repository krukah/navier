//! The pre-trade check impls folded by [`RiskGate`](crate::RiskGate): each reads a
//! [`RiskContext`](crate::RiskContext) and clamps/scales/vetoes a `base::TargetBook` in
//! place, reporting a [`Verdict`](crate::Verdict). Add a check by extending the pipeline,
//! not editing the gate.

mod fat_finger;
mod inventory_cap;
mod min_notional;
mod price_band;
mod reduce_only;

pub use fat_finger::*;
pub use inventory_cap::*;
pub use min_notional::*;
pub use price_band::*;
pub use reduce_only::*;
