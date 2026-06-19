//! The quote-currency notional newtype and the venue min-notional floor.

use crate::error::CoreError;
use crate::price::Price;
use crate::qty::Qty;
use crate::scale::SCALE_I128;

/// The `$10` minimum order notional, as a [`Notional`] mantissa (scaled by
/// `10^SCALE_DECIMALS`).
pub const MIN_NOTIONAL_USD: Notional = Notional(10 * SCALE_I128);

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

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS` (e.g. a configured
    /// notional budget/bucket), mirroring [`Price::from_mantissa`](crate::Price::from_mantissa).
    pub const fn from_mantissa(mantissa: i128) -> Self {
        Notional(mantissa)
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
    use crate::asset_id::AssetId;
    use crate::instrument::Instrument;

    fn sol() -> Instrument {
        // SOL-like: szDecimals = 2.
        Instrument::new(AssetId::new(2), "SOL", 2, 20)
    }

    #[test]
    fn notional_enforces_ten_dollar_minimum() {
        let i = sol();
        let price = i.price(100.0).nearest().unwrap();
        // 0.05 * 100 = $5 < $10 ⇒ rejected.
        let small = i.qty(0.05).nearest().unwrap();
        assert!(Notional::checked_order(price, small).is_err());
        // 0.2 * 100 = $20 ⇒ ok.
        let ok = i.qty(0.2).nearest().unwrap();
        let n = Notional::checked_order(price, ok).unwrap();
        assert!(n.meets_min());
        assert!((n.as_f64() - 20.0).abs() < 1e-6);
    }
}
