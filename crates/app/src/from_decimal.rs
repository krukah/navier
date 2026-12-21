use base::{Notional, Pxx, Qty, SignedQty};

/// Edge conversion from an `f64` (a config value or a venue reading) into a `base` fixed-point
/// newtype at scale `10^8`. Startup and control-plane only; no `f64` reaches the order path.
pub(crate) trait FromDecimal: Sized {
    fn from_mantissa(mantissa: i64) -> Self;

    fn from_f64(value: f64) -> Self {
        Self::from_mantissa(Self::mantissa(value))
    }

    /// The one lossy edge conversion, hence the allow: truncation below `1e-8` is intended.
    #[allow(clippy::cast_possible_truncation)]
    fn mantissa(value: f64) -> i64 {
        (value * 1e8) as i64
    }
}

impl FromDecimal for Pxx {
    fn from_mantissa(mantissa: i64) -> Self {
        Self::from_mantissa(mantissa)
    }
}

impl FromDecimal for Qty {
    fn from_mantissa(mantissa: i64) -> Self {
        Self::from_mantissa(mantissa)
    }
}

impl FromDecimal for SignedQty {
    fn from_mantissa(mantissa: i64) -> Self {
        Self::from_mantissa(mantissa)
    }
}

impl FromDecimal for Notional {
    /// A USD amount: `value` dollars, built as that price times one unit.
    fn from_f64(value: f64) -> Self {
        Self::of(Pxx::from_f64(value), Qty::from_f64(1.0))
    }

    fn from_mantissa(mantissa: i64) -> Self {
        Self::from_mantissa(i128::from(mantissa))
    }
}
