//! The venue-valid, tick-aware price newtype.
//!
//! No `f64` ever represents a price on the order path: venue rounding happens in the
//! constructor, exactly once, via [`Instrument::price`](crate::Instrument::price).

use crate::error::CoreError;
use crate::fixed::{Mantissa, Rounding};
use crate::instrument::{Instrument, MAX_SIG_FIGS};

/// A venue-valid, tick-aware price with an integer mantissa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pxx(i64);

impl Pxx {
    /// Normalize a venue decimal string (`px`) exactly, without re-rounding. Rejects
    /// non-positive or malformed input.
    pub fn from_decimal_str(s: &str) -> Result<Self, CoreError> {
        match Mantissa::parse(s)? {
            m if m > 0 => Ok(Pxx(m)),
            m => Err(CoreError::InvalidPrice(Mantissa::new(m).as_f64())),
        }
    }

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS`, already venue-valid.
    #[must_use]
    pub const fn from_mantissa(mantissa: i64) -> Self {
        Pxx(mantissa)
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    #[must_use]
    pub const fn mantissa(self) -> i64 {
        self.0
    }

    /// Lossy conversion to `f64`, for signal math and display only — never the order path.
    #[must_use]
    pub fn as_f64(self) -> f64 {
        Mantissa::new(self.mantissa()).as_f64()
    }

    /// Round `raw` to venue validity for `inst`: at most `MAX_DECIMALS - szDecimals` places and,
    /// for non-integers, at most [`MAX_SIG_FIGS`] significant figures. Precision handling is
    /// `f64`-based; exact `MAX_DECIMALS` edge cases are unverified against the live SDK.
    pub(crate) fn round(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
        if !raw.is_finite() || raw <= 0.0 {
            return Err(CoreError::InvalidPrice(raw));
        }
        let max_decimals = inst.max_price_decimals() as i32;
        let mut v = mode.to_decimals(raw, max_decimals);
        // Integer prices are venue-valid at any significant figures; only non-integers are capped.
        if v.fract() != 0.0 {
            v = mode.to_sig_figs(v, MAX_SIG_FIGS);
            v = mode.to_decimals(v, max_decimals);
        }
        match Mantissa::round(v) {
            Some(mantissa) if mantissa > 0 => Ok(Pxx(mantissa)),
            _ => Err(CoreError::InvalidPrice(raw)),
        }
    }
}
