//! Per-instrument pre-trade limits (RISK §2–3).

use base::*;

/// The per-instrument limit configuration the gate enforces (RISK §2–3). Values are injected
/// config — calibrated off liquidity/equity, pulled from HL `meta` for leverage, reviewed on
/// a cadence (ADR-0005) — never baked in. The `risk` crate owns the *mechanics*; the numbers
/// are the operator's.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    price_band_bps: u32,
    max_level_qty: Qty,
    max_level_notional: Notional,
    q_max: Qty,
}

impl Limits {
    /// Limits from a price-sanity band (bps vs mark, §2.1), per-level size and notional caps
    /// (fat-finger, §2.2), and a hard `|q|` inventory cap (§3.1).
    pub fn new(
        price_band_bps: u32,
        max_level_qty: Qty,
        max_level_notional: Notional,
        q_max: Qty,
    ) -> Self {
        Self {
            price_band_bps,
            max_level_qty,
            max_level_notional,
            q_max,
        }
    }

    /// Price-sanity band half-width in basis points around mark (§2.1).
    pub fn price_band_bps(self) -> u32 {
        self.price_band_bps
    }

    /// Absolute per-level size cap (§2.2).
    pub fn max_level_qty(self) -> Qty {
        self.max_level_qty
    }

    /// Absolute per-level notional cap (§2.2).
    pub fn max_level_notional(self) -> Notional {
        self.max_level_notional
    }

    /// Hard cap on `|position|`; worst-case post-fill inventory must stay within it (§3.1).
    pub fn q_max(self) -> Qty {
        self.q_max
    }
}
