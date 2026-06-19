//! The default same-level conflict policy: sum sizes (ALLOCATOR §3.1, §4.3).

use base::Qty;

use crate::conflict_policy::ConflictPolicy;
use crate::quote_intent::QuoteIntent;

/// The default [`ConflictPolicy`]: aggregate the bucket's sizes, and the merged level is
/// reduce-only only if **every** contributor is — a single risk-increasing contributor makes
/// the level risk-increasing (ALLOCATOR §3.1, §4.3, the pinned reduce-only rule). Strategy
/// priority / urgency weighting (ALLOCATOR §4.2) is a future policy behind the same trait.
#[derive(Clone, Copy, Debug, Default)]
pub struct SumMerge;

impl ConflictPolicy for SumMerge {
    fn resolve(&self, intents: &[QuoteIntent]) -> (Qty, bool) {
        let size: i64 = intents.iter().map(|i| i.qty().mantissa()).sum();
        let reduce_only = intents.iter().all(QuoteIntent::is_reduce_only);
        (Qty::from_mantissa(size), reduce_only)
    }
}
