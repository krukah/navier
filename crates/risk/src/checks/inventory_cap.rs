//! Per-instrument inventory cap.

use base::*;

use crate::check::RiskCheck;
use crate::context::RiskContext;
use crate::verdict::Verdict;

/// Bounds the risk-increasing side so worst-case post-fill `|q|` (every level fills) stays
/// within `q_max`: no headroom ⇒ veto the side; over headroom ⇒ scale all its
/// sizes proportionally (preserving the Allocator's shape). The reducing side is never shrunk.
pub struct InventoryCap;

impl RiskCheck for InventoryCap {
    fn check(&self, levels: &mut Vec<TargetLevel>, side: Side, ctx: &RiskContext) -> Verdict {
        if !ctx.increasing(side) {
            return Verdict::Passed;
        }
        let headroom = ctx.limits().q_max().mantissa() - ctx.position().magnitude().mantissa();
        if headroom <= 0 {
            if levels.is_empty() {
                return Verdict::Passed;
            }
            levels.clear();
            return Verdict::Vetoed;
        }
        let sum: i64 = levels.iter().map(|l| l.qty().mantissa()).sum();
        if sum <= headroom {
            return Verdict::Passed;
        }
        for level in levels.iter_mut() {
            let scaled = i128::from(level.qty().mantissa()) * i128::from(headroom) / i128::from(sum);
            // `headroom < sum`, so `scaled` is below the level's own size and fits; 0 is the safe floor.
            let scaled = i64::try_from(scaled).unwrap_or(0);
            *level = TargetLevel::new(level.price(), Qty::from_mantissa(scaled), level.is_reduce_only());
        }
        Verdict::Scaled
    }
}
