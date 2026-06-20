//! The price builder minted by an instrument: [`Instrument::price`] → [`PxxQuote`] →
//! a rounding terminal. Encapsulates `(instrument, rounding)` and puts the maker-rounding
//! intent at the call site (CONVENTIONS §1, §10).

use crate::error::CoreError;
use crate::fixed::Rounding;
use crate::instrument::Instrument;
use crate::pxx::Pxx;
use crate::side::Side;

impl Instrument {
    /// Begin building a venue-valid [`Pxx`] for this instrument from raw math. Choose a
    /// rounding terminal on the returned [`PxxQuote`] (e.g. `.nearest()`,
    /// `.passive(side)`).
    pub fn price(&self, raw: f64) -> PxxQuote<'_> {
        PxxQuote { ins: self, raw }
    }
}

/// A pending price conversion: raw math plus the instrument whose tick rules govern it.
/// Inert until a rounding terminal is called, which yields the rounded, venue-valid
/// [`Pxx`] (or [`CoreError::InvalidPrice`] for non-finite/non-positive input).
#[must_use = "a PxxQuote does nothing until a rounding terminal (e.g. .nearest()) is called"]
pub struct PxxQuote<'ins> {
    ins: &'ins Instrument,
    raw: f64,
}

impl PxxQuote<'_> {
    /// Round to the nearest valid price.
    pub fn nearest(self) -> Result<Pxx, CoreError> {
        self.rounding(Rounding::Nearest)
    }

    /// Round down (toward zero) — the passive direction for a bid.
    pub fn down(self) -> Result<Pxx, CoreError> {
        self.rounding(Rounding::Down)
    }

    /// Round up — the passive direction for an ask.
    pub fn up(self) -> Result<Pxx, CoreError> {
        self.rounding(Rounding::Up)
    }

    /// Round passively for `side`: a bid rounds down, an ask rounds up, so a maker quote
    /// is never rounded *through* the spread (CONVENTIONS §1).
    pub fn passive(self, side: Side) -> Result<Pxx, CoreError> {
        self.rounding(match side {
            Side::Bid => Rounding::Down,
            Side::Ask => Rounding::Up,
        })
    }

    /// Round under an explicit [`Rounding`] mode.
    pub fn rounding(self, mode: Rounding) -> Result<Pxx, CoreError> {
        Pxx::round(self.raw, self.ins, mode)
    }
}
