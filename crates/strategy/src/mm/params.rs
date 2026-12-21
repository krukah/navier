//! Parameters for the placeholder microprice maker (`MARKET_MAKING` §5.2).

use base::*;

/// Ladder parameters for [`MicroPricer`](crate::MicroPricer) — a **placeholder**, not
/// the calibrated AS/GLFT set. `half`/`step` are price offsets (in price units, not the
/// reservation-price/`sigma`-derived `c1`/`c2` of `MARKET_MAKING` §1.3); `rungs` is `N` per
/// side and `size` is a flat per-rung `base_size`. Injected config; the real MM replaces this
/// with the calibrated parameter set when it lands.
///
/// `rungs` is the count of quote-ladder steps **this strategy places per side** — distinct from
/// the substrate's book-`levels` (how many order-book depth levels the signals consume). Same
/// intuition, different module and different degree of freedom; they are not coupled.
#[derive(Clone, Copy, Debug)]
pub struct MmParams {
    half: Pxx,
    step: Pxx,
    rungs: u8,
    size: Qty,
    skew: Pxx,
}

impl MmParams {
    /// A ladder of `rungs` per side, the nearest `half` off the reservation price and
    /// each subsequent rung `step` deeper, every rung sized `size`. `skew` is the inventory lean
    /// (price shift per unit of signed inventory): the ladder centers on `microprice − skew·q`, so a
    /// short book leans bids up to buy back and a long book leans asks down to sell. `skew = 0`
    /// recovers the symmetric placeholder (`MARKET_MAKING` §1.2 — the AS inventory-skew intuition,
    /// linear pending the GLFT `q·σ·c2` form).
    pub fn new(half: Pxx, step: Pxx, rungs: u8, size: Qty, skew: Pxx) -> Self {
        Self {
            half,
            step,
            rungs,
            size,
            skew,
        }
    }

    /// Price offset from the microprice to the nearest (touch) rung.
    pub fn half(self) -> Pxx {
        self.half
    }

    /// Price offset between successive rungs.
    pub fn step(self) -> Pxx {
        self.step
    }

    /// Rungs per side (`N`).
    pub fn rungs(self) -> u8 {
        self.rungs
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
