//! Fixed-point money and size newtypes: [`Price`], [`Qty`], [`Notional`].
//!
//! The single most load-bearing convention in the codebase (CONVENTIONS §1): no `f64`
//! ever represents a price or a size on the order path. These are integer-mantissa
//! fixed-point types, and venue rounding + the `$10` min-notional are enforced *in the
//! constructor, exactly once* — float math is permitted only inside signal/strategy
//! code and is converted here before any intent leaves a strategy.
//!
//! Backing representation (Phase-0, provisional): a scaled `i64` mantissa for price and
//! size, `i128` for notional. The final choice (`i64` vs `i128` vs `rust_decimal`) is a
//! benchmarked open question (CONVENTIONS §1, Open questions); this module is the single
//! place it would change.

use crate::error::CoreError;
use crate::instrument::{Instrument, MAX_SIG_FIGS};

/// Decimal places in the fixed-point mantissa backing [`Price`] and [`Qty`]. Large
/// enough to represent any venue-valid perp price/size exactly (perps cap at
/// `MAX_DECIMALS = 6`).
pub const SCALE_DECIMALS: u32 = 8;
const SCALE: i64 = 100_000_000; // 10^SCALE_DECIMALS
const SCALE_I128: i128 = 100_000_000;

/// The `$10` minimum order notional, as a [`Notional`] mantissa (scaled by
/// `10^SCALE_DECIMALS`).
pub const MIN_NOTIONAL_USD: Notional = Notional(10 * SCALE_I128);

/// How to resolve a raw value that falls between two representable points.
///
/// Maker quoting uses *passive* rounding (a bid rounds down, an ask rounds up) so a
/// quote is never rounded *through* the spread; the caller picks the direction per
/// side. `Nearest` is for non-directional conversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// Round to the nearest representable value (ties away from zero).
    Nearest,
    /// Round toward negative infinity (down).
    Down,
    /// Round toward positive infinity (up).
    Up,
}

impl Rounding {
    fn apply(self, x: f64) -> f64 {
        match self {
            Rounding::Nearest => x.round(),
            Rounding::Down => x.floor(),
            Rounding::Up => x.ceil(),
        }
    }
}

/// Round `x` to `decimals` decimal places (which may be negative, e.g. rounding to the
/// nearest thousand) under `mode`.
fn round_to_decimals(x: f64, decimals: i32, mode: Rounding) -> f64 {
    let factor = 10f64.powi(decimals);
    mode.apply(x * factor) / factor
}

/// Round `x` to at most `sig_figs` significant figures under `mode`.
fn round_to_sig_figs(x: f64, sig_figs: u32, mode: Rounding) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let magnitude = x.abs().log10().floor() as i32;
    let decimals = sig_figs as i32 - 1 - magnitude;
    round_to_decimals(x, decimals, mode)
}

/// A venue-valid, tick-aware price. Integer-mantissa fixed point; constructed only via
/// [`Price::from_f64`] (which rounds to venue validity) or [`Price::from_mantissa`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Price(i64);

impl Price {
    /// Build a price from raw strategy/signal math, rounding to venue validity for
    /// `inst`: at most `MAX_DECIMALS - szDecimals` decimal places **and**, for non-
    /// integer prices, at most [`MAX_SIG_FIGS`] significant figures.
    ///
    /// Rounding happens here and nowhere else (CONVENTIONS §1). Returns
    /// [`CoreError::InvalidPrice`] for non-finite or non-positive input — those cannot
    /// be rounded into validity.
    ///
    /// Note (Phase-0, provisional): precision handling is `f64`-based; exact `MAX_DECIMALS`
    /// perp edge cases are TODO-VERIFY against the live SDK (`docs/venue/HYPERLIQUID.md`).
    pub fn from_f64(raw: f64, inst: &Instrument, mode: Rounding) -> Result<Self, CoreError> {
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
}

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

/// A value in quote currency (USD): `price * size`. Backed by `i128` because the
/// product of two scaled mantissas needs the headroom. The venue's `$10` minimum is
/// enforced via [`Notional::checked_order`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Notional(i128);

impl Notional {
    /// Compute the (unchecked) notional of `price * qty`.
    pub fn of(price: Price, qty: Qty) -> Self {
        // Both mantissas are scaled by SCALE; their product is scaled by SCALE^2, so
        // divide once by SCALE to land back at SCALE.
        let raw = price.mantissa() as i128 * qty.mantissa() as i128 / SCALE_I128;
        Notional(raw)
    }

    /// Compute the notional of an order and reject it if it falls below the venue
    /// minimum (`$10`). This is the type-level enforcement of the min-notional floor
    /// (CONVENTIONS §1); call it at intent → target-book conversion.
    pub fn checked_order(price: Price, qty: Qty) -> Result<Self, CoreError> {
        let n = Notional::of(price, qty);
        if n >= MIN_NOTIONAL_USD {
            Ok(n)
        } else {
            Err(CoreError::BelowMinNotional {
                got: n.as_f64(),
                min: MIN_NOTIONAL_USD.as_f64(),
            })
        }
    }

    /// Whether this notional meets the venue minimum.
    pub fn meets_min(self) -> bool {
        self >= MIN_NOTIONAL_USD
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    pub const fn mantissa(self) -> i128 {
        self.0
    }

    /// Lossy conversion to `f64`, for display/reporting only.
    pub fn as_f64(self) -> f64 {
        self.0 as f64 / SCALE_I128 as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::AssetId;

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
        assert!(Price::from_f64(f64::NAN, &i, Rounding::Nearest).is_err());
        assert!(Price::from_f64(f64::INFINITY, &i, Rounding::Nearest).is_err());
        assert!(Price::from_f64(0.0, &i, Rounding::Nearest).is_err());
        assert!(Price::from_f64(-1.0, &i, Rounding::Nearest).is_err());
    }

    #[test]
    fn rejects_non_finite_and_non_positive_qty() {
        let i = btc();
        assert!(Qty::from_f64(f64::NAN, &i, Rounding::Nearest).is_err());
        assert!(Qty::from_f64(0.0, &i, Rounding::Nearest).is_err());
        assert!(Qty::from_f64(-0.5, &i, Rounding::Nearest).is_err());
    }

    #[test]
    fn price_rounds_to_five_sig_figs_for_btc() {
        // 50000.123 has too many sig figs (and decimals): nearest valid is the integer.
        let p = Price::from_f64(50_000.123, &btc(), Rounding::Nearest).unwrap();
        assert_eq!(p.as_f64(), 50_000.0);
    }

    #[test]
    fn price_respects_decimal_cap_for_sol() {
        // SOL max 4 decimals; 142.123456 -> 142.1235 (nearest), still <= 5 sig figs? 7 figs.
        // Non-integer ⇒ also capped to 5 sig figs ⇒ 142.12.
        let p = Price::from_f64(142.123456, &sol(), Rounding::Nearest).unwrap();
        assert_eq!(p.as_f64(), 142.12);
    }

    #[test]
    fn passive_rounding_directions_differ() {
        let down = Price::from_f64(142.126, &sol(), Rounding::Down).unwrap();
        let up = Price::from_f64(142.126, &sol(), Rounding::Up).unwrap();
        assert!(up.as_f64() >= down.as_f64());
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
    fn notional_enforces_ten_dollar_minimum() {
        let i = sol();
        let price = Price::from_f64(100.0, &i, Rounding::Nearest).unwrap();
        // 0.05 * 100 = $5 < $10 ⇒ rejected.
        let small = Qty::from_f64(0.05, &i, Rounding::Nearest).unwrap();
        assert!(Notional::checked_order(price, small).is_err());
        // 0.2 * 100 = $20 ⇒ ok.
        let ok = Qty::from_f64(0.2, &i, Rounding::Nearest).unwrap();
        let n = Notional::checked_order(price, ok).unwrap();
        assert!(n.meets_min());
        assert!((n.as_f64() - 20.0).abs() < 1e-6);
    }

    #[test]
    fn mantissa_round_trips() {
        let p = Price::from_mantissa(123_456_789);
        assert_eq!(p.mantissa(), 123_456_789);
    }
}
