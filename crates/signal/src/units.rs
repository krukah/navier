use base::SCALE_DECIMALS;

/// A fixed-point mantissa (scaled by `10^SCALE_DECIMALS`) read as `f64` units. Signals expose
/// `f64`; the sums stay exact in the mantissa, so only the final read is lossy.
pub(crate) trait Units {
    fn units(self) -> f64;
}

impl Units for f64 {
    fn units(self) -> f64 {
        self / f64::from(10u32.pow(SCALE_DECIMALS))
    }
}

impl Units for i128 {
    fn units(self) -> f64 {
        (self as f64).units()
    }
}

impl Units for i64 {
    fn units(self) -> f64 {
        i128::from(self).units()
    }
}
