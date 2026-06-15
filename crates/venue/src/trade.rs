//! A public trade print, normalized to `base` vocabulary. SKETCH (ADR-0004).

use base::{AssetId, Price, Qty, Side};

/// A public trade print.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trade {
    /// Instrument the trade occurred on.
    pub asset: AssetId,
    /// Aggressor side (the side that crossed the spread).
    pub aggressor: Side,
    /// Executed price.
    pub price: Price,
    /// Executed size.
    pub qty: Qty,
}
