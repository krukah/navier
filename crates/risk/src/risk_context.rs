//! The read-only context a [`RiskCheck`](crate::RiskCheck) evaluates against (RISK §2–3).

use base::*;

use crate::limits::Limits;

/// The inputs every pre-trade check reads: the current signed position, the venue mark (the
/// price-sanity reference, §2.1), and the limit config. Passed by reference to each check in
/// the gate's fold so the checks stay pure functions of `(levels, side, context)`.
#[derive(Clone, Copy, Debug)]
pub struct RiskContext {
    position: SignedQty,
    mark: Price,
    limits: Limits,
}

impl RiskContext {
    /// The context for one instrument's gate pass.
    pub fn new(position: SignedQty, mark: Price, limits: Limits) -> Self {
        Self {
            position,
            mark,
            limits,
        }
    }

    /// The current signed position.
    pub fn position(self) -> SignedQty {
        self.position
    }

    /// The venue mark price.
    pub fn mark(self) -> Price {
        self.mark
    }

    /// The limit config.
    pub fn limits(self) -> Limits {
        self.limits
    }

    /// Whether filling a level on `side` increases `|position|` — the risk-increasing side
    /// (RISK §3.1). A flat position increases on both sides.
    pub fn increasing(self, side: Side) -> bool {
        self.position().side().is_none_or(|leaning| leaning == side)
    }

    /// The `[lo, hi]` mark-relative price-sanity band, as price mantissas (RISK §2.1).
    pub fn band(self) -> (i64, i64) {
        let bps = self.limits().price_band_bps() as i128;
        let m = self.mark().mantissa() as i128;
        (
            (m * (10_000 - bps) / 10_000) as i64,
            (m * (10_000 + bps) / 10_000) as i64,
        )
    }
}
