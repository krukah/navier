//! The venue-valid, tick-aware price newtype and its builder.
//!
//! The single most load-bearing convention in the codebase (CONVENTIONS §1): no `f64`
//! ever represents a price on the order path. [`Price`] is an integer-mantissa fixed-
//! point type, and venue rounding is enforced *in the constructor, exactly once* — float
//! math is permitted only inside signal/strategy code and is converted here, via
//! [`Instrument::price`], before any intent leaves a strategy.

use crate::error::CoreError;
use crate::instrument::{Instrument, MAX_SIG_FIGS};
use crate::rounding::{Rounding, round_to_decimals, round_to_sig_figs};
use crate::scale::{SCALE, SCALE_DECIMALS, parse_scaled};
use crate::side::Side;

/// A venue-valid, tick-aware price. Integer-mantissa fixed point; built from raw math via
/// [`Instrument::price`], from a venue string via [`Price::from_decimal_str`], or directly
/// via [`Price::from_mantissa`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Price(i64);

impl Price {
    /// Normalize a venue decimal string (`px`) into a price, exactly. The venue already
    /// sends venue-valid prices, so this parses without re-rounding (CONVENTIONS §1).
    /// Rejects non-positive or malformed input.
    pub fn from_decimal_str(s: &str) -> Result<Self, CoreError> {
        match parse_scaled(s, SCALE_DECIMALS)? {
            m if m > 0 => Ok(Price(m)),
            m => Err(CoreError::InvalidPrice(m as f64 / SCALE as f64)),
        }
    }

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS`. For
    /// deserialization / venue normalization where the value is already venue-valid.
    pub const fn from_mantissa(mantissa: i64) -> Self {
        Price(mantissa)
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    pub const fn mantissa(self) -> i64 {
        self.0
    }

    /// Lossy conversion to `f64`, for signal math and display only — never for the
    /// order path.
    pub fn as_f64(self) -> f64 {
        self.0 as f64 / SCALE as f64
    }

    /// Round `raw` to venue validity for `inst`: at most `MAX_DECIMALS - szDecimals`
    /// decimal places **and**, for non-integer prices, at most [`MAX_SIG_FIGS`]
    /// significant figures. Rounding happens here and nowhere else (CONVENTIONS §1).
    ///
    /// Note (Phase-0, provisional): precision handling is `f64`-based; exact `MAX_DECIMALS`
    /// perp edge cases are TODO-VERIFY against the live SDK (`docs/venue/HYPERLIQUID.md`).
    fn round(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
        if !raw.is_finite() || raw <= 0.0 {
            return Err(CoreError::InvalidPrice(raw));
        }
        let max_decimals = inst.max_price_decimals() as i32;
        let mut v = round_to_decimals(raw, max_decimals, mode);
        // Integer prices are always venue-valid regardless of significant figures; only
        // non-integers are constrained to MAX_SIG_FIGS.
        if v.fract() != 0.0 {
            v = round_to_sig_figs(v, MAX_SIG_FIGS, mode);
            v = round_to_decimals(v, max_decimals, mode);
        }
        let mantissa = (v * SCALE as f64).round() as i64;
        if mantissa <= 0 {
            return Err(CoreError::InvalidPrice(raw));
        }
        Ok(Price(mantissa))
    }
}

impl Instrument {
    /// Begin building a venue-valid [`Price`] for this instrument from raw math. Choose a
    /// rounding terminal on the returned [`PriceQuote`] (e.g. `.nearest()`,
    /// `.passive(side)`).
    pub fn price(&self, raw: f64) -> PriceQuote<'_> {
        PriceQuote { inst: self, raw }
    }
}

/// A pending price conversion: raw math plus the instrument whose tick rules govern it.
/// Inert until a rounding terminal is called, which yields the rounded, venue-valid
/// [`Price`] (or [`CoreError::InvalidPrice`] for non-finite/non-positive input).
#[must_use = "a PriceQuote does nothing until a rounding terminal (e.g. .nearest()) is called"]
pub struct PriceQuote<'a> {
    inst: &'a Instrument,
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
        Price::round(self.raw, self.inst, mode)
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
    fn price_rounds_to_five_sig_figs_for_btc() {
        // 50000.123 has too many sig figs (and decimals): nearest valid is the integer.
        assert_eq!(
            btc().price(50_000.123).nearest().unwrap().as_f64(),
            50_000.0
        );
    }

    #[test]
    fn price_respects_decimal_cap_for_sol() {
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
        // A bid rounds down, an ask rounds up.
        assert_eq!(
            i.price(142.126).passive(Side::Bid).unwrap(),
            i.price(142.126).down().unwrap()
        );
        assert_eq!(
            i.price(142.126).passive(Side::Ask).unwrap(),
            i.price(142.126).up().unwrap()
        );
    }

    #[test]
    fn mantissa_round_trips() {
        assert_eq!(Price::from_mantissa(123_456_789).mantissa(), 123_456_789);
    }

    #[test]
    fn decimal_strings_parse_exactly() {
        assert_eq!(
            Price::from_decimal_str("104250.0").unwrap().as_f64(),
            104_250.0
        );
        assert_eq!(
            Price::from_decimal_str("0.04321").unwrap().as_f64(),
            0.043_21
        );
        assert_eq!(
            Price::from_decimal_str("142").unwrap(),
            Price::from_mantissa(142 * 100_000_000)
        );
    }

    #[test]
    fn decimal_strings_reject_garbage() {
        assert!(Price::from_decimal_str("").is_err());
        assert!(Price::from_decimal_str("abc").is_err());
        assert!(Price::from_decimal_str("1.2.3").is_err());
        assert!(Price::from_decimal_str("0").is_err()); // non-positive price
        assert!(Price::from_decimal_str("1.123456789").is_err()); // too many fractional digits
    }
}
