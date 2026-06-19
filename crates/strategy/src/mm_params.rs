//! Parameters for the placeholder microprice maker (MARKET_MAKING §5.2).

use base::*;

/// Ladder parameters for [`MicropriceMaker`](crate::MicropriceMaker) — a **placeholder**, not
/// the calibrated AS/GLFT set. `half_spread`/`step` are price offsets (in price units, not the
/// reservation-price/`sigma`-derived `c1`/`c2` of MARKET_MAKING §1.3); `levels` is `N` per
/// side and `size` is a flat per-rung `base_size`. Injected config; the real MM replaces this
/// with the calibrated parameter set when it lands.
#[derive(Clone, Copy, Debug)]
pub struct MmParams {
    half_spread: Price,
    step: Price,
    levels: u8,
    size: Qty,
}

impl MmParams {
    /// A ladder of `levels` rungs per side, the nearest `half_spread` off the microprice and
    /// each subsequent rung `step` deeper, every rung sized `size`.
    pub fn new(half_spread: Price, step: Price, levels: u8, size: Qty) -> Self {
        Self {
            half_spread,
            step,
            levels,
            size,
        }
    }

    /// Price offset from the microprice to the nearest (touch) rung.
    pub fn half_spread(self) -> Price {
        self.half_spread
    }

    /// Price offset between successive rungs.
    pub fn step(self) -> Price {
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
}
