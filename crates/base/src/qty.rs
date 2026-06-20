//! The venue-valid order/position size newtype.
//!
//! Like [`Price`](crate::price::Price), an integer-mantissa fixed-point type: no `f64`
//! ever represents a size on the order path (CONVENTIONS §1). Rounding to the
//! instrument's `szDecimals` is enforced in the constructor, exactly once, via
//! [`Instrument::qty`](crate::Instrument::qty).

use crate::error::CoreError;
use crate::instrument::Instrument;
use crate::rounding::{Rounding, round_to_decimals};
use crate::scale::{SCALE, SCALE_DECIMALS, parse_scaled};

/// A venue-valid order/position size, rounded to the instrument's `szDecimals`. Built from
/// raw math via [`Instrument::qty`](crate::Instrument::qty), from a venue string via
/// [`Qty::from_decimal_str`], or directly via [`Qty::from_mantissa`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Qty(i64);

impl Qty {
    /// Normalize a venue decimal string (`sz`) into a size, exactly. Allows zero (an L2
    /// diff sets size `0` to remove a level); rejects negative or malformed input.
    pub fn from_decimal_str(s: &str) -> Result<Self, CoreError> {
        match parse_scaled(s, SCALE_DECIMALS)? {
            m if m >= 0 => Ok(Qty(m)),
            _ => Err(CoreError::InvalidQty(0.0)),
        }
    }

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS`.
    pub const fn from_mantissa(mantissa: i64) -> Self {
        Qty(mantissa)
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    pub const fn mantissa(self) -> i64 {
        self.0
    }

    /// Lossy conversion to `f64`, for signal math and display only.
    pub fn as_f64(self) -> f64 {
        self.mantissa() as f64 / SCALE as f64
    }

    /// Round `raw` to the instrument's `szDecimals`. Returns [`CoreError::InvalidQty`] for
    /// non-finite or non-positive input. Reached via [`Instrument::qty`](crate::Instrument::qty).
    pub(crate) fn round(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
        if !raw.is_finite() || raw <= 0.0 {
            return Err(CoreError::InvalidQty(raw));
        }
        let v = round_to_decimals(raw, inst.sz_decimals() as i32, mode);
        let mantissa = (v * SCALE as f64).round() as i64;
        if mantissa <= 0 {
            return Err(CoreError::InvalidQty(raw));
        }
        Ok(Qty(mantissa))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_strings_parse_exactly() {
        // Size zero is a valid level removal.
        assert_eq!(Qty::from_decimal_str("0").unwrap().mantissa(), 0);
        assert_eq!(Qty::from_decimal_str("1.25").unwrap().as_f64(), 1.25);
    }
}
