//! Cross-margin math replicating the venue's formulas for `sim`, in USD `f64` off the order path.
//! Mark drives margin and liquidation; oracle drives funding.

use crate::side::Side;

/// Cross-margin math at one max leverage — the tier-reduced cap for the position's notional
/// (see [`crate::Instrument::max_leverage_at`]). Live code prefers venue-reported margin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrossMargin(u8);

impl CrossMargin {
    /// Margin math at `max_leverage`.
    #[must_use]
    pub const fn new(max_leverage: u8) -> Self {
        Self(max_leverage)
    }

    /// Maintenance margin fraction `MMF = 1 / (2 · max_leverage)`; `0` when `max_leverage = 0`.
    #[must_use]
    pub fn maintenance_fraction(self) -> f64 {
        let Self(max_leverage) = self;
        if max_leverage == 0 { 0.0 } else { 1.0 / (2.0 * f64::from(max_leverage)) }
    }

    /// Maintenance margin required (USD) for a position of `notional` (USD).
    #[must_use]
    pub fn maintenance(self, notional: f64) -> f64 {
        self.maintenance_fraction() * notional.abs()
    }

    /// Cross liquidation price `entry − side · margin_available / (|size| · (1 − MMF · side))`, where
    /// `margin_available` is account value minus total maintenance margin (USD). `None` when `size`
    /// is zero or the denominator vanishes. Informational, not an order-path value.
    #[must_use]
    pub fn liquidation_price(self, entry: f64, side: Side, size: f64, margin_available: f64) -> Option<f64> {
        let size = size.abs();
        if size == 0.0 {
            return None;
        }
        let sign = side.sign();
        let denom = size * (1.0 - self.maintenance_fraction() * sign);
        if denom == 0.0 {
            return None;
        }
        Some(entry - sign * margin_available / denom)
    }

    /// Fractional distance `|liq − mark| / mark`, the headroom a risk guard watches; `None` at zero.
    #[must_use]
    pub fn liquidation_distance(mark: f64, liquidation: f64) -> Option<f64> {
        if mark == 0.0 { None } else { Some((liquidation - mark).abs() / mark) }
    }
}
