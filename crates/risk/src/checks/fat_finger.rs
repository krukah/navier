//! Per-level fat-finger size cap (RISK §2.2).

use base::*;

use crate::risk_check::RiskCheck;
use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// Clamps each level's size to the per-level fat-finger caps (RISK §2.2): the absolute lot cap
/// and the notional cap (`floor(max_notional / price)`), whichever binds — a structural guard
/// against a miscalibrated strategy independent of inventory limits.
pub struct FatFinger;

impl RiskCheck for FatFinger {
    fn check(&self, levels: &mut Vec<TargetLevel>, _: Side, ctx: &RiskContext) -> Verdict {
        let limits = ctx.limits();
        let scale = 10i128.pow(SCALE_DECIMALS);
        let mut verdict = Verdict::Passed;
        for level in levels.iter_mut() {
            let by_notional = (limits.max_level_notional().mantissa() * scale
                / level.price().mantissa() as i128) as i64;
            let capped = level
                .qty()
                .mantissa()
                .min(limits.max_level_qty().mantissa())
                .min(by_notional);
            if capped < level.qty().mantissa() {
                *level = TargetLevel::new(
                    level.price(),
                    Qty::from_mantissa(capped),
                    level.is_reduce_only(),
                );
                verdict.bump(Verdict::Clamped);
            }
        }
        verdict
    }
}
