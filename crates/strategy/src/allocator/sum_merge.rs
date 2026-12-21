//! The default same-level conflict policy: sum sizes.

use base::Qty;

use crate::allocator::ConflictPolicy;
use crate::framework::QuoteIntent;

/// The default [`ConflictPolicy`]: aggregate the bucket's sizes, and the merged level is
/// reduce-only only if **every** contributor is — a single risk-increasing contributor makes
/// the level risk-increasing (the pinned reduce-only rule). Strategy
/// priority / urgency weighting is a future policy behind the same trait.
#[derive(Clone, Copy, Debug, Default)]
pub struct SumMerge;

impl ConflictPolicy for SumMerge {
    fn resolve(&self, intents: &[QuoteIntent]) -> (Qty, bool) {
        let size = intents.iter().map(|i| i.qty().mantissa()).sum::<i64>();
        let reduce_only = intents.iter().all(QuoteIntent::is_reduce_only);
        (Qty::from_mantissa(size), reduce_only)
    }
}
