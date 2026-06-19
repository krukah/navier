//! Price-sanity band check (RISK §2.1).

use base::*;

use crate::risk_check::RiskCheck;
use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// Clamps each quote inward to the mark-relative sanity band (RISK §2.1): a bid above the band
/// top or an ask below the band bottom is pulled to the edge; deep quotes on the safe side
/// pass (an inventory question, §3, not a price hazard).
pub struct PriceBand;

impl RiskCheck for PriceBand {
    fn check(&self, levels: &mut Vec<TargetLevel>, side: Side, ctx: &RiskContext) -> Verdict {
        let (lo, hi) = ctx.band();
        let mut verdict = Verdict::Passed;
        for level in levels.iter_mut() {
            let edge = match side {
                Side::Bid if level.price().mantissa() > hi => Some(hi),
                Side::Ask if level.price().mantissa() < lo => Some(lo),
                _ => None,
            };
            if let Some(edge) = edge {
                *level = TargetLevel::new(
                    Price::from_mantissa(edge),
                    level.qty(),
                    level.is_reduce_only(),
                );
                verdict.bump(Verdict::Clamped);
            }
        }
        verdict
    }
}
