//! Per-level fat-finger size cap.

use base::*;

use crate::check::RiskCheck;
use crate::context::RiskContext;
use crate::verdict::Verdict;

/// Clamps each level's size to the per-level fat-finger caps: the absolute lot cap
/// and the notional cap (`floor(max_notional / price)`), whichever binds — a structural guard
/// against a miscalibrated strategy independent of inventory limits.
pub struct FatFinger;

impl RiskCheck for FatFinger {
    fn check(&self, levels: &mut Vec<TargetLevel>, _: Side, ctx: &RiskContext) -> Verdict {
        let limits = ctx.limits();
        let scale = 10i128.pow(SCALE_DECIMALS);
        let mut verdict = Verdict::Passed;
        for level in levels.iter_mut() {
            let by_notional = limits.max_level_notional().mantissa() * scale / i128::from(level.price().mantissa());
            // A notional cap beyond the i64 mantissa range never binds.
            let by_notional = i64::try_from(by_notional).unwrap_or(i64::MAX);
            let capped = level
                .qty()
                .mantissa()
                .min(limits.max_level_qty().mantissa())
                .min(by_notional);
            if capped < level.qty().mantissa() {
                *level = TargetLevel::new(level.price(), Qty::from_mantissa(capped), level.is_reduce_only());
                verdict.bump(Verdict::Clamped);
            }
        }
        verdict
    }
}
