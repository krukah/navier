//! The read-only context a [`RiskCheck`](crate::RiskCheck) evaluates against.

use base::*;

use crate::limits::Limits;

/// The inputs every pre-trade check reads: the current signed position, the venue mark (the
/// price-sanity reference), and the limit config. Passed by reference to each check in
/// the gate's fold so the checks stay pure functions of `(levels, side, context)`.
#[derive(Clone, Copy, Debug)]
pub struct RiskContext {
    position: SignedQty,
    mark: Pxx,
    limits: Limits,
}

impl RiskContext {
    /// The context for one instrument's gate pass.
    #[must_use]
    pub fn new(position: SignedQty, mark: Pxx, limits: Limits) -> Self {
        Self { position, mark, limits }
    }

    /// The current signed position.
    #[must_use]
    pub fn position(self) -> SignedQty {
        self.position
    }

    /// The venue mark price.
    #[must_use]
    pub fn mark(self) -> Pxx {
        self.mark
    }

    /// The limit config.
    #[must_use]
    pub fn limits(self) -> Limits {
        self.limits
    }

    /// Whether filling a level on `side` increases `|position|`; a flat position increases on both.
    #[must_use]
    pub fn increasing(self, side: Side) -> bool {
        self.position().side().is_none_or(|leaning| leaning == side)
    }

    /// The `[lo, hi]` mark-relative price-sanity band, as price mantissas.
    #[must_use]
    pub fn band(self) -> (i64, i64) {
        let bps = i128::from(self.limits().price_band_bps());
        let m = i128::from(self.mark().mantissa());
        ((m * (10_000 - bps) / 10_000) as i64, (m * (10_000 + bps) / 10_000) as i64)
    }
}
