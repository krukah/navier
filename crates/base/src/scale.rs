//! Fixed-point scaling primitives shared by the money/size newtypes ([`Price`], [`Qty`],
//! `Notional`): the mantissa scale and exact decimal-string parsing. No `f64` round-trip.
//!
//! [`Price`]: crate::price::Price
//! [`Qty`]: crate::qty::Qty

use crate::error::CoreError;

/// Decimal places in the fixed-point mantissa backing [`Price`] and [`Qty`]. Large
/// enough to represent any venue-valid perp price/size exactly (perps cap at
/// `MAX_DECIMALS = 6`).
///
/// [`Price`]: crate::price::Price
/// [`Qty`]: crate::qty::Qty
pub const SCALE_DECIMALS: u32 = 8;

/// The mantissa scale (`10^SCALE_DECIMALS`) for the `i64`-backed price/size types.
pub(crate) const SCALE: i64 = 100_000_000;

/// The mantissa scale (`10^SCALE_DECIMALS`) widened for the `i128`-backed notional.
pub(crate) const SCALE_I128: i128 = 100_000_000;

/// Parse a non-negative decimal string into a mantissa scaled by `10^decimals`,
/// exactly (no float round-trip). Rejects malformed input, more than `decimals`
/// fractional digits, or overflow. Venue `px`/`sz` strings arrive already venue-valid,
/// so this normalizes without re-rounding (CONVENTIONS §1).
pub(crate) fn parse_scaled(s: &str, decimals: u32) -> Result<i64, CoreError> {
    let malformed = || CoreError::MalformedDecimal(s.to_string());
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    if frac.len() as u32 > decimals
        || (!frac.is_empty() && !frac.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(malformed());
    }
    let int: i64 = if int.is_empty() {
        0
    } else {
        int.parse().map_err(|_| malformed())?
    };
    let frac_val: i64 = if frac.is_empty() {
        0
    } else {
        frac.parse().map_err(|_| malformed())?
    };
    let scale = 10i64.checked_pow(decimals).ok_or_else(malformed)?;
    let frac_scale = 10i64
        .checked_pow(decimals - frac.len() as u32)
        .ok_or_else(malformed)?;
    int.checked_mul(scale)
        .and_then(|i| i.checked_add(frac_val * frac_scale))
        .ok_or_else(malformed)
}
