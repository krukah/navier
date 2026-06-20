//! The size builder minted by an instrument: [`Instrument::qty`] → [`QtyQuote`] → a
//! rounding terminal. Encapsulates `(instrument, rounding)` (CONVENTIONS §1, §10).

use crate::error::CoreError;
use crate::instrument::Instrument;
use crate::qty::Qty;
use crate::rounding::Rounding;

impl Instrument {
    /// Begin building a venue-valid [`Qty`] for this instrument from raw math. Choose a
    /// rounding terminal on the returned [`QtyQuote`] (e.g. `.down()` to never over-size).
    pub fn qty(&self, raw: f64) -> QtyQuote<'_> {
        QtyQuote { ins: self, raw }
    }
}

/// A pending size conversion: raw math plus the instrument whose `szDecimals` governs it.
/// Inert until a rounding terminal is called, which yields the rounded [`Qty`] (or
/// [`CoreError::InvalidQty`] for non-finite/non-positive input).
#[must_use = "a QtyQuote does nothing until a rounding terminal (e.g. .down()) is called"]
pub struct QtyQuote<'ins> {
    ins: &'ins Instrument,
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
        Qty::round(self.raw, self.ins, mode)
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
    fn rounds_to_sz_decimals() {
        // SOL szDecimals = 2: 1.2399 -> 1.24 nearest, 1.23 down.
        assert_eq!(sol().qty(1.2399).nearest().unwrap().as_f64(), 1.24);
        assert_eq!(sol().qty(1.2399).down().unwrap().as_f64(), 1.23);
    }
}
