//! The fixed-point mantissa scale shared by [`Pxx`], [`Qty`] and `Notional`.
//!
//! [`Pxx`]: crate::pxx::Pxx
//! [`Qty`]: crate::qty::Qty

/// Decimal places in the fixed-point mantissa backing [`Pxx`] and [`Qty`]: enough for any
/// venue-valid perp price/size (perps cap at `MAX_DECIMALS = 6`).
///
/// [`Pxx`]: crate::pxx::Pxx
/// [`Qty`]: crate::qty::Qty
pub const SCALE_DECIMALS: u32 = 8;

/// The mantissa scale (`10^SCALE_DECIMALS`) widened for the `i128`-backed notional.
pub(crate) const SCALE_I128: i128 = 100_000_000;
