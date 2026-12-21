//! Conversions between fixed-point mantissas and their decimal or `f64` forms.

use crate::error::CoreError;
use crate::fixed::SCALE_DECIMALS;

/// A fixed-point mantissa scaled by `10^SCALE_DECIMALS`, wide enough for every newtype's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mantissa(i128);

impl Mantissa {
    /// `10^SCALE_DECIMALS` as an `f64`, exact.
    const SCALE_F64: f64 = 100_000_000.0;

    /// Wrap a scaled mantissa.
    pub(crate) fn new(m: impl Into<i128>) -> Self {
        Self(m.into())
    }

    /// Parse a decimal string exactly (no float round-trip). Venue strings arrive already
    /// venue-valid, so this normalizes without re-rounding.
    pub(crate) fn parse(s: &str) -> Result<i64, CoreError> {
        let (int, frac) = s.split_once('.').unwrap_or((s, ""));
        let digits = u32::try_from(frac.len())
            .ok()
            .filter(|d| *d <= SCALE_DECIMALS)
            .ok_or(CoreError::ExcessDecimals { digits: frac.len() })?;
        if !frac.is_empty() && !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CoreError::MalformedDecimal);
        }
        let int: i64 = if int.is_empty() {
            0
        } else {
            int.parse().map_err(|_| CoreError::MalformedDecimal)?
        };
        let frac: i64 = if frac.is_empty() {
            0
        } else {
            frac.parse().map_err(|_| CoreError::MalformedDecimal)?
        };
        let scale = 10i64.checked_pow(SCALE_DECIMALS).ok_or(CoreError::DecimalOverflow)?;
        let frac_scale = 10i64
            .checked_pow(SCALE_DECIMALS - digits)
            .ok_or(CoreError::DecimalOverflow)?;
        int.checked_mul(scale)
            .and_then(|i| i.checked_add(frac * frac_scale))
            .ok_or(CoreError::DecimalOverflow)
    }

    /// Round a finite `f64` onto the mantissa grid; `None` when it does not fit an `i64`.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "`round()` leaves an integer and the range check precedes the cast"
    )]
    pub(crate) fn round(v: f64) -> Option<i64> {
        let scaled = (v * Self::SCALE_F64).round();
        (scaled.is_finite() && scaled.abs() < 9.2e18).then_some(scaled as i64)
    }

    /// The value as `f64`, for display and signal math only.
    #[allow(
        clippy::cast_precision_loss,
        reason = "the f64 view is lossy by intent; the order path keeps the mantissa"
    )]
    pub(crate) fn as_f64(self) -> f64 {
        self.0 as f64 / Self::SCALE_F64
    }
}
