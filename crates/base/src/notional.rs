//! The quote-currency notional newtype and the venue min-notional floor.

use crate::error::CoreError;
use crate::fixed::{SCALE_DECIMALS, SCALE_I128, parse_scaled};
use crate::pxx::Pxx;
use crate::qty::Qty;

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
    pub const fn of(price: Pxx, qty: Qty) -> Self {
        // Both mantissas are scaled by SCALE; their product is scaled by SCALE^2, so
        // divide once by SCALE to land back at SCALE.
        Notional(price.mantissa() as i128 * qty.mantissa() as i128 / SCALE_I128)
    }

    /// Compute the notional of an order and reject it if it falls below the venue
    /// minimum (`$10`). This is the type-level enforcement of the min-notional floor
    /// (CONVENTIONS §1); call it at intent → target-book conversion.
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
    pub fn qualifies(self) -> bool {
        self >= MIN_NOTIONAL_USD
    }

    /// Construct directly from a mantissa scaled by `10^SCALE_DECIMALS` (e.g. a configured
    /// notional budget/bucket), mirroring [`Pxx::from_mantissa`](crate::Pxx::from_mantissa).
    pub const fn from_mantissa(mantissa: i128) -> Self {
        Notional(mantissa)
    }

    /// Parse a venue USD decimal string (e.g. a margin-tier `lowerBound`) into a notional,
    /// exactly (no float round-trip). Startup metadata only — never the hot path.
    pub fn from_decimal(s: &str) -> Result<Self, CoreError> {
        parse_scaled(s, SCALE_DECIMALS).map(|m| Notional(i128::from(m)))
    }

    /// The raw mantissa (scaled by `10^SCALE_DECIMALS`).
    pub const fn mantissa(self) -> i128 {
        self.0
    }

    /// Lossy conversion to `f64`, for display/reporting only.
    pub fn as_f64(self) -> f64 {
        self.mantissa() as f64 / SCALE_I128 as f64
    }
}
