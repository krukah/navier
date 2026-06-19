//! The same-level conflict-resolution seam (ALLOCATOR §4.2).

use base::Qty;

use crate::quote_intent::QuoteIntent;

/// How the intents that land in one `(asset, side, price)` bucket resolve into a single
/// level's size and reduce-only flag (ALLOCATOR §4.2). A seam holding the open priority/
/// weighting decision behind an interface: [`SumMerge`](crate::SumMerge) (sum sizes,
/// reduce-only iff all contributors are) is the default; a `StrategyId`-priority / `Urgency`-
/// weighted policy is a drop-in once that scheme is settled (ALLOCATOR Open questions).
pub trait ConflictPolicy {
    /// Resolve a same-`(asset, side, price)` bucket of intents into `(size, reduce_only)`.
    fn resolve(&self, intents: &[QuoteIntent]) -> (Qty, bool);
}
