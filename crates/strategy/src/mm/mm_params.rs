//! Parameters for the placeholder microprice maker (MARKET_MAKING §5.2).

use base::*;

/// Ladder parameters for [`MicropriceMaker`](crate::MicropriceMaker) — a **placeholder**, not
/// the calibrated AS/GLFT set. `half_spread`/`step` are price offsets (in price units, not the
/// reservation-price/`sigma`-derived `c1`/`c2` of MARKET_MAKING §1.3); `levels` is `N` per
/// side and `size` is a flat per-rung `base_size`. Injected config; the real MM replaces this
/// with the calibrated parameter set when it lands.
#[derive(Clone, Copy, Debug)]
pub struct MmParams {
    half_spread: Pxx,
    step: Pxx,
    levels: u8,
    size: Qty,
    skew: Pxx,
}

impl MmParams {
    /// A ladder of `levels` rungs per side, the nearest `half_spread` off the reservation price and
    /// each subsequent rung `step` deeper, every rung sized `size`. `skew` is the inventory lean
    /// (price shift per unit of signed inventory): the ladder centers on `microprice − skew·q`, so a
    /// short book leans bids up to buy back and a long book leans asks down to sell. `skew = 0`
    /// recovers the symmetric placeholder (MARKET_MAKING §1.2 — the AS inventory-skew intuition,
    /// linear pending the GLFT `q·σ·c2` form).
    pub fn new(half_spread: Pxx, step: Pxx, levels: u8, size: Qty, skew: Pxx) -> Self {
        Self {
            half_spread,
            step,
            levels,
            size,
            skew,
        }
    }

    /// Price offset from the microprice to the nearest (touch) rung.
    pub fn half_spread(self) -> Pxx {
        self.half_spread
    }

    /// Price offset between successive rungs.
    pub fn step(self) -> Pxx {
        self.step
    }

    /// Rungs per side (`N`).
    pub fn levels(self) -> u8 {
        self.levels
    }

    /// Flat per-rung size (`base_size`).
    pub fn size(self) -> Qty {
        self.size
    }

    /// Inventory skew: price shift per unit of signed inventory (`0` = symmetric).
    pub fn skew(self) -> Pxx {
        self.skew
    }
}
