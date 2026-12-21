//! The sim's lossy `f64` conversions, one per concept, so each cast is justified once.

use base::{Notional, SCALE_DECIMALS};

/// Lossy conversions between fixed-point / integer counts and `f64` accounting math.
pub(crate) struct Float;

impl Float {
    /// A signed fixed-point rate mantissa (scaled by `10^SCALE_DECIMALS`) as an `f64` fraction.
    #[allow(clippy::cast_precision_loss, reason = "rate mantissas sit far below 2^52; accounting is f64")]
    pub(crate) fn rate(mantissa: i64) -> f64 {
        mantissa as f64 / Self::scale()
    }

    /// A USD amount as a fixed-point [`Notional`], truncating sub-mantissa dust.
    #[allow(clippy::cast_possible_truncation, reason = "a margin-tier lookup key; dust truncation is the intent")]
    pub(crate) fn notional(usd: f64) -> Notional {
        Notional::from_mantissa((usd * Self::scale()) as i128)
    }

    /// An event count as `f64`, for ratios and means.
    #[allow(clippy::cast_precision_loss, reason = "counts never approach 2^52")]
    pub(crate) fn count(n: u64) -> f64 {
        n as f64
    }

    fn scale() -> f64 {
        10f64.powi(SCALE_DECIMALS.cast_signed())
    }
}
