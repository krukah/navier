//! The quote-currency notional newtype and the venue min-notional floor.

use crate::error::CoreError;
use crate::fixed::{Mantissa, SCALE_I128};
use crate::pxx::Pxx;
use crate::qty::Qty;

/// The `$10` minimum order notional, as a [`Notional`] mantissa (scaled by
/// `10^SCALE_DECIMALS`).
pub const MIN_NOTIONAL_USD: Notional = Notional(10 * SCALE_I128);

/// A value in quote currency (USD): `price * size`. Backed by `i128` because the product of two
/// scaled mantissas needs the headroom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Notional(i128);

impl Notional {
    /// Compute the (unchecked) notional of `price * qty`.
    #[must_use]
    pub const fn of(price: Pxx, qty: Qty) -> Self {
        // The product of two SCALE-scaled mantissas is scaled by SCALE^2; divide once to land at SCALE.
        Notional(price.mantissa() as i128 * qty.mantissa() as i128 / SCALE_I128)
    }

    /// The notional of an order, rejected below the venue minimum (`$10`). Call it at
    /// intent → target-book conversion.
    pub fn checked_order(price: Pxx, qty: Qty) -> Result<Self, CoreError> {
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
    #[must_use]
    pub fn qualifies(self) -> bool {
        self >= MIN_NOTIONAL_USD
    }

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS`.
    #[must_use]
    pub const fn from_mantissa(mantissa: i128) -> Self {
        Notional(mantissa)
    }

    /// Parse a venue USD decimal string (e.g. a margin-tier `lowerBound`) exactly. Startup only.
    pub fn from_decimal(s: &str) -> Result<Self, CoreError> {
        Mantissa::parse(s).map(|m| Notional(i128::from(m)))
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    #[must_use]
    pub const fn mantissa(self) -> i128 {
        self.0
    }

    /// Lossy conversion to `f64`, for display/reporting only.
    #[must_use]
    pub fn as_f64(self) -> f64 {
        Mantissa::new(self.mantissa()).as_f64()
    }
}
