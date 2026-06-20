//! The price builder minted by an instrument: [`Instrument::price`] → [`PriceQuote`] →
//! a rounding terminal. Encapsulates `(instrument, rounding)` and puts the maker-rounding
//! intent at the call site (CONVENTIONS §1, §10).

use crate::error::CoreError;
use crate::instrument::Instrument;
use crate::price::Price;
use crate::rounding::Rounding;
use crate::side::Side;

impl Instrument {
    /// Begin building a venue-valid [`Price`] for this instrument from raw math. Choose a
    /// rounding terminal on the returned [`PriceQuote`] (e.g. `.nearest()`,
    /// `.passive(side)`).
    pub fn price(&self, raw: f64) -> PriceQuote<'_> {
        PriceQuote { ins: self, raw }
    }
}

/// A pending price conversion: raw math plus the instrument whose tick rules govern it.
/// Inert until a rounding terminal is called, which yields the rounded, venue-valid
/// [`Price`] (or [`CoreError::InvalidPrice`] for non-finite/non-positive input).
#[must_use = "a PriceQuote does nothing until a rounding terminal (e.g. .nearest()) is called"]
pub struct PriceQuote<'ins> {
    ins: &'ins Instrument,
    raw: f64,
}

impl PriceQuote<'_> {
    /// Round to the nearest valid price.
    pub fn nearest(self) -> Result<Price, CoreError> {
        self.rounding(Rounding::Nearest)
    }

    /// Round down (toward zero) — the passive direction for a bid.
    pub fn down(self) -> Result<Price, CoreError> {
        self.rounding(Rounding::Down)
    }

    /// Round up — the passive direction for an ask.
    pub fn up(self) -> Result<Price, CoreError> {
        self.rounding(Rounding::Up)
    }

    /// Round passively for `side`: a bid rounds down, an ask rounds up, so a maker quote
    /// is never rounded *through* the spread (CONVENTIONS §1).
    pub fn passive(self, side: Side) -> Result<Price, CoreError> {
        self.rounding(match side {
            Side::Bid => Rounding::Down,
            Side::Ask => Rounding::Up,
        })
    }

    /// Round under an explicit [`Rounding`] mode.
    pub fn rounding(self, mode: Rounding) -> Result<Price, CoreError> {
        Price::round(self.raw, self.ins, mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asset_id::AssetId;

    fn btc() -> Instrument {
        // BTC-like: szDecimals = 5 ⇒ max 1 price decimal, and <=5 sig figs.
        Instrument::new(AssetId::new(0), "BTC", 5, 50)
    }

    fn sol() -> Instrument {
        // SOL-like: szDecimals = 2 ⇒ max 4 price decimals.
        Instrument::new(AssetId::new(2), "SOL", 2, 20)
    }

    #[test]
    fn rejects_non_finite_and_non_positive_price() {
        let i = btc();
        assert!(i.price(f64::NAN).nearest().is_err());
        assert!(i.price(f64::INFINITY).nearest().is_err());
        assert!(i.price(0.0).nearest().is_err());
        assert!(i.price(-1.0).nearest().is_err());
    }

    #[test]
    fn rounds_to_five_sig_figs_for_btc() {
        // 50000.123 has too many sig figs (and decimals): nearest valid is the integer.
        assert_eq!(
            btc().price(50_000.123).nearest().unwrap().as_f64(),
            50_000.0
        );
    }

    #[test]
    fn respects_decimal_cap_for_sol() {
        // SOL max 4 decimals; non-integer ⇒ also capped to 5 sig figs ⇒ 142.12.
        assert_eq!(sol().price(142.123456).nearest().unwrap().as_f64(), 142.12);
    }

    #[test]
    fn passive_rounds_by_side() {
        let i = sol();
        assert!(
            i.price(142.126).passive(Side::Ask).unwrap()
                >= i.price(142.126).passive(Side::Bid).unwrap()
        );
        assert_eq!(
            i.price(142.126).passive(Side::Bid).unwrap(),
            i.price(142.126).down().unwrap()
        );
        assert_eq!(
            i.price(142.126).passive(Side::Ask).unwrap(),
            i.price(142.126).up().unwrap()
        );
    }
}
