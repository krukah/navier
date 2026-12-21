//! The venue-valid order/position size newtype.
//!
//! Like [`Pxx`](crate::pxx::Pxx), no `f64` ever represents a size on the order path: rounding to
//! `szDecimals` happens in the constructor, once, via [`Instrument::qty`](crate::Instrument::qty).

use crate::error::CoreError;
use crate::fixed::{Mantissa, Rounding};
use crate::instrument::Instrument;

/// A venue-valid order/position size, rounded to the instrument's `szDecimals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Qty(i64);

impl Qty {
    /// Normalize a venue decimal string (`sz`) exactly. Allows zero (an L2 diff removes a level
    /// with size `0`); rejects negative or malformed input.
    pub fn from_decimal_str(s: &str) -> Result<Self, CoreError> {
        match Mantissa::parse(s)? {
            m if m >= 0 => Ok(Qty(m)),
            _ => Err(CoreError::InvalidQty(0.0)),
        }
    }

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS`.
    #[must_use]
    pub const fn from_mantissa(mantissa: i64) -> Self {
        Qty(mantissa)
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    #[must_use]
    pub const fn mantissa(self) -> i64 {
        self.0
    }

    /// Lossy conversion to `f64`, for signal math and display only.
    #[must_use]
    pub fn as_f64(self) -> f64 {
        Mantissa::new(self.mantissa()).as_f64()
    }

    /// Round `raw` to the instrument's `szDecimals`, rejecting non-finite or non-positive input.
    pub(crate) fn round(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
        if !raw.is_finite() || raw <= 0.0 {
            return Err(CoreError::InvalidQty(raw));
        }
        let v = mode.to_decimals(raw, i32::from(inst.sz_decimals()));
        match Mantissa::round(v) {
            Some(mantissa) if mantissa > 0 => Ok(Qty(mantissa)),
            _ => Err(CoreError::InvalidQty(raw)),
        }
    }
}
