//! The size builder minted by an instrument: [`Instrument::qty`] → [`QtyQuote`] → a
//! rounding terminal. Encapsulates `(instrument, rounding)`.

use crate::error::CoreError;
use crate::fixed::Rounding;
use crate::instrument::Instrument;
use crate::qty::Qty;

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

impl<'ins> QtyQuote<'ins> {
    const fn ins(&self) -> &'ins Instrument {
        self.ins
    }

    const fn raw(&self) -> f64 {
        self.raw
    }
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
        Qty::round(self.raw(), self.ins(), mode)
    }
}
