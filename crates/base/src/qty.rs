//! The venue-valid order/position size newtype.
//!
//! Like [`Price`](crate::price::Price), an integer-mantissa fixed-point type: no `f64`
//! ever represents a size on the order path (CONVENTIONS §1). Rounding to the
//! instrument's `szDecimals` is enforced in the constructor, exactly once.

use crate::error::CoreError;
use crate::instrument::Instrument;
use crate::rounding::{Rounding, round_to_decimals};
use crate::scale::{SCALE, SCALE_DECIMALS, parse_scaled};

/// A venue-valid order/position size, rounded to the instrument's `szDecimals`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Qty(i64);

impl Qty {
    /// Build a size from raw math, rounding to the instrument's `szDecimals` under
    /// `mode`. Returns [`CoreError::InvalidQty`] for non-finite or non-positive input.
    pub fn from_f64(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_id::AssetId;

    fn btc() -> Instrument {
        // BTC-like: szDecimals = 5.
        Instrument::new(AssetId::new(0), "BTC", 5, 50)
    }

    fn sol() -> Instrument {
        // SOL-like: szDecimals = 2.
        Instrument::new(AssetId::new(2), "SOL", 2, 20)
    }

    #[test]
    fn rejects_non_finite_and_non_positive_qty() {
        let i = btc();
        assert!(Qty::from_f64(f64::NAN, &i, Rounding::Nearest).is_err());
        assert!(Qty::from_f64(0.0, &i, Rounding::Nearest).is_err());
        assert!(Qty::from_f64(-0.5, &i, Rounding::Nearest).is_err());
    }

    #[test]
    fn qty_rounds_to_sz_decimals() {
        // SOL szDecimals = 2: 1.2399 -> 1.24 nearest, 1.23 down.
        assert_eq!(
            Qty::from_f64(1.2399, &sol(), Rounding::Nearest)
                .unwrap()
                .as_f64(),
            1.24
        );
        assert_eq!(
            Qty::from_f64(1.2399, &sol(), Rounding::Down)
                .unwrap()
                .as_f64(),
            1.23
        );
    }

    #[test]
    fn decimal_strings_parse_exactly() {
        // Size zero is a valid level removal.
        assert_eq!(Qty::from_decimal_str("0").unwrap().mantissa(), 0);
        assert_eq!(Qty::from_decimal_str("1.25").unwrap().as_f64(), 1.25);
    }
}
