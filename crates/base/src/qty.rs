//! The venue-valid order/position size newtype and its builder.
//!
//! Like [`Price`](crate::price::Price), an integer-mantissa fixed-point type: no `f64`
//! ever represents a size on the order path (CONVENTIONS §1). Rounding to the
//! instrument's `szDecimals` is enforced in the constructor, exactly once, via
//! [`Instrument::qty`].

use crate::error::CoreError;
use crate::instrument::Instrument;
use crate::rounding::{Rounding, round_to_decimals};
use crate::scale::{SCALE, SCALE_DECIMALS, parse_scaled};

/// A venue-valid order/position size, rounded to the instrument's `szDecimals`. Built from
/// raw math via [`Instrument::qty`], from a venue string via [`Qty::from_decimal_str`], or
/// directly via [`Qty::from_mantissa`].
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
        self.0 as f64 / SCALE as f64
    }

    /// Round `raw` to the instrument's `szDecimals`. Returns [`CoreError::InvalidQty`] for
    /// non-finite or non-positive input.
    fn round(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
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

impl Instrument {
    /// Begin building a venue-valid [`Qty`] for this instrument from raw math. Choose a
    /// rounding terminal on the returned [`QtyQuote`] (e.g. `.down()` to never over-size).
    pub fn qty(&self, raw: f64) -> QtyQuote<'_> {
        QtyQuote { inst: self, raw }
    }
}

/// A pending size conversion: raw math plus the instrument whose `szDecimals` governs it.
/// Inert until a rounding terminal is called, which yields the rounded [`Qty`] (or
/// [`CoreError::InvalidQty`] for non-finite/non-positive input).
#[must_use = "a QtyQuote does nothing until a rounding terminal (e.g. .down()) is called"]
pub struct QtyQuote<'a> {
    inst: &'a Instrument,
    raw: f64,
}

impl QtyQuote<'_> {
    /// Round to the nearest valid size.
    pub fn nearest(self) -> Result<Qty, CoreError> {
        self.rounding(Rounding::Nearest)
    }

    /// Round down — never over-size relative to the raw value.
    pub fn down(self) -> Result<Qty, CoreError> {
        self.rounding(Rounding::Down)
    }

    /// Round up.
    pub fn up(self) -> Result<Qty, CoreError> {
        self.rounding(Rounding::Up)
    }

    /// Round under an explicit [`Rounding`] mode.
    pub fn rounding(self, mode: Rounding) -> Result<Qty, CoreError> {
        Qty::round(self.raw, self.inst, mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_id::AssetId;

    fn btc() -> Instrument {
        Instrument::new(AssetId::new(0), "BTC", 5, 50)
    }

    fn sol() -> Instrument {
        Instrument::new(AssetId::new(2), "SOL", 2, 20)
    }

    #[test]
    fn rejects_non_finite_and_non_positive_qty() {
        let i = btc();
        assert!(i.qty(f64::NAN).nearest().is_err());
        assert!(i.qty(0.0).nearest().is_err());
        assert!(i.qty(-0.5).nearest().is_err());
    }

    #[test]
    fn qty_rounds_to_sz_decimals() {
        // SOL szDecimals = 2: 1.2399 -> 1.24 nearest, 1.23 down.
        assert_eq!(sol().qty(1.2399).nearest().unwrap().as_f64(), 1.24);
        assert_eq!(sol().qty(1.2399).down().unwrap().as_f64(), 1.23);
    }

    #[test]
    fn decimal_strings_parse_exactly() {
        // Size zero is a valid level removal.
        assert_eq!(Qty::from_decimal_str("0").unwrap().mantissa(), 0);
        assert_eq!(Qty::from_decimal_str("1.25").unwrap().as_f64(), 1.25);
    }
}
