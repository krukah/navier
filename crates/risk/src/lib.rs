//! `risk` — pre-trade risk on the composed target book, in the hot loop after composition and
//! before OMS diffing: clamp, scale or veto levels, and escalate the trading posture.
//!
//! [`RiskGate::admit`] folds a pipeline of composable [`RiskCheck`]s, each reading a
//! [`RiskContext`] and reporting a [`Verdict`]; [`MarginGuard`] escalates the [`Posture`] from
//! account-wide margin health. Aggregate gross/net/leverage scaling is a future check.

mod check;
mod checks;
mod context;
mod gate;
mod limits;
mod margin;
mod posture;
mod verdict;

#[cfg(test)]
mod tests;

pub use check::*;
pub use checks::*;
pub use context::*;
pub use gate::*;
pub use limits::*;
pub use margin::*;
pub use posture::*;
pub use verdict::*;
