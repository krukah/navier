//! The composable pre-trade check seam (RISK §2–3).

use base::{Side, TargetLevel};

use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// One pre-trade check, applied to one side of the composed target in place (RISK §2–3). The
/// gate folds a pipeline of these — `PriceBand`, `FatFinger`, `ReduceOnly`, `InventoryCap`,
/// `MinNotional` today — so a new check (drawdown, leverage, toxicity widening) composes by
/// adding an impl, never by editing the gate. Each check mutates `levels` (clamp / scale /
/// drop) and returns the most severe [`Verdict`] it applied.
pub trait RiskCheck {
    /// Apply the check to `side`'s levels (best-first) under `ctx`, returning its verdict.
    fn check(&self, levels: &mut Vec<TargetLevel>, side: Side, ctx: &RiskContext) -> Verdict;
}
