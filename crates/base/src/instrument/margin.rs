//! Per-asset margin tiers: max leverage steps down as position notional grows. Sourced from the
//! venue `meta` `marginTables` at startup, keyed onto each [`Instrument`].
//!
//! [`Instrument`]: crate::instrument::Instrument

use crate::notional::Notional;

/// One margin tier: from `lower_bound` notional upward (until the next tier), max leverage is
/// capped at `max_leverage`. Tiers are ordered ascending by `lower_bound`; the first tier starts
/// at zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarginTier {
    lower_bound: Notional,
    max_leverage: u8,
}

impl MarginTier {
    /// Construct a tier from its `lower_bound` notional and the leverage cap that applies at or
    /// above it.
    #[must_use]
    pub fn new(lower_bound: Notional, max_leverage: u8) -> Self {
        Self {
            lower_bound,
            max_leverage,
        }
    }

    /// Notional at or above which this tier's cap applies.
    #[must_use]
    pub fn lower_bound(&self) -> Notional {
        self.lower_bound
    }

    /// Max leverage allowed within this tier.
    #[must_use]
    pub fn max_leverage(&self) -> u8 {
        self.max_leverage
    }
}
