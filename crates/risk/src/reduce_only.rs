//! Reduce-only enforcement (RISK §2.4 rule 1).

use base::{Side, TargetLevel};

use crate::risk_check::RiskCheck;
use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// Vetoes a reduce-only level on the **risk-increasing** side — it would grow `|position|`,
/// which is a stale sign in a strategy or the Allocator (RISK §2.4 rule 1). Reduce-only levels
/// on the reducing side (legitimately shedding inventory) are kept.
pub struct ReduceOnly;

impl RiskCheck for ReduceOnly {
    fn check(&self, levels: &mut Vec<TargetLevel>, side: Side, ctx: &RiskContext) -> Verdict {
        if !ctx.increasing(side) {
            return Verdict::Passed;
        }
        let before = levels.len();
        levels.retain(|level| !level.is_reduce_only());
        if levels.len() < before {
            Verdict::Vetoed
        } else {
            Verdict::Passed
        }
    }
}
