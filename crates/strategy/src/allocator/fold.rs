//! The composition-operator seam.

use std::collections::BTreeMap;

use base::{AssetId, TargetBook};

use crate::allocator::Budget;
use crate::framework::IntentBuf;

/// The composition operator: the deterministic fold from a tick's
/// [`QuoteIntent`](crate::QuoteIntent)s into one venue-facing [`TargetBook`] per instrument,
/// before risk and the OMS. [`Portfolio`](crate::Portfolio) is the default; other netting or
/// budgeting policies drop in behind this seam. Same inputs give the same book in any order.
pub trait Allocator {
    /// Compose all of this tick's intents into one target book per instrument, sized under the
    /// per-instrument `budget`.
    fn compose(&self, intents: &IntentBuf, budget: &Budget) -> BTreeMap<AssetId, TargetBook>;
}
