//! Minimum-notional check (RISK §2.3).

use base::*;

use crate::risk_check::RiskCheck;
use crate::risk_context::RiskContext;
use crate::verdict::Verdict;

/// Drops any level below the `$10` venue min-notional as unrealizable (RISK §2.3) — runs last,
/// after clamps and scaling may have shrunk a level under the floor.
pub struct MinNotional;

impl RiskCheck for MinNotional {
    fn check(&self, levels: &mut Vec<TargetLevel>, _: Side, _: &RiskContext) -> Verdict {
        let before = levels.len();
        levels.retain(|level| level.notional() >= MIN_NOTIONAL_USD);
        if levels.len() < before {
            Verdict::Vetoed
        } else {
            Verdict::Passed
        }
    }
}
