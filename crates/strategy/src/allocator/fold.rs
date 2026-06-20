//! The composition-operator seam (ALLOCATOR §1).

use std::collections::BTreeMap;

use base::{AssetId, TargetBook};

use crate::allocator::Budget;
use crate::framework::IntentBuf;

/// The composition operator: the deterministic fold from a tick's [`QuoteIntent`]s into one
/// venue-facing [`TargetBook`] per instrument, before risk and the OMS (ALLOCATOR §1). A seam,
/// not a fixed struct — [`Portfolio`](crate::Portfolio) (net-opposing + same-side-merge +
/// size-under-budget) is the default impl; an alternate composition (e.g. a different netting
/// or budgeting policy) is a drop-in behind this trait. Pure and deterministic: same inputs →
/// same target book regardless of strategy evaluation order (ALLOCATOR §5).
///
/// [`QuoteIntent`]: crate::QuoteIntent
pub trait Allocator {
    /// Compose all of this tick's intents into one target book per instrument, sized under the
    /// per-instrument `budget`.
    fn compose(&self, intents: &IntentBuf, budget: &Budget) -> BTreeMap<AssetId, TargetBook>;
}
