//! Parameters for the placeholder microprice maker.

use base::*;

/// Ladder parameters for [`MicroPricer`](crate::MicroPricer), a **placeholder** for the
/// calibrated AS/GLFT set. `half`/`step` are price offsets, `size` a flat per-rung size, and
/// `rungs` the quote steps placed per side, unrelated to the substrate's book `levels`.
#[derive(Clone, Copy, Debug)]
pub struct MmParams {
    half: Pxx,
    step: Pxx,
    rungs: u8,
    size: Qty,
    skew: Pxx,
}

impl MmParams {
    /// `rungs` per side, the nearest `half` off the reservation price and each next `step`
    /// deeper, all sized `size`. `skew` shifts the center to `microprice − skew·q`, so a short
    /// book leans bids up and a long book leans asks down; `skew = 0` is symmetric.
    #[must_use]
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
    #[must_use]
    pub fn half(self) -> Pxx {
        self.half
    }

    #[must_use]
    pub fn step(self) -> Pxx {
        self.step
    }

    #[must_use]
    pub fn rungs(self) -> u8 {
        self.rungs
    }

    /// Flat per-rung size (`base_size`).
    #[must_use]
    pub fn size(self) -> Qty {
        self.size
    }

    /// Inventory skew: price shift per unit of signed inventory (`0` = symmetric).
    #[must_use]
    pub fn skew(self) -> Pxx {
        self.skew
    }
}
