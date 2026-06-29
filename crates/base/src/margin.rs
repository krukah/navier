//! Pure cross-margin math (HYPERLIQUID.md §12.4). All amounts are USD `f64` — this is account
//! accounting off the order path (CONVENTIONS §5.2), like the sibling ledger math in `sim`. Mark
//! drives margin and liquidation; oracle drives funding — never conflate them (§8).
//!
//! These formulas are the venue's own, replicated for `sim` (which has no venue to poll). Live code
//! should prefer the venue-reported margin fields from `clearinghouseState` and fall back to these
//! only when that telemetry is stale.

use crate::side::Side;

/// Maintenance margin fraction `MMF = 1 / (2 · max_leverage)`: maintenance margin is half the
/// initial margin at max leverage (i.e. liquidation leverage is `2 ·` max leverage). `0` for a
/// nonsensical `max_leverage = 0`.
pub fn maintenance_margin_fraction(max_leverage: u8) -> f64 {
    if max_leverage == 0 {
        0.0
    } else {
        1.0 / (2.0 * max_leverage as f64)
    }
}

/// Maintenance margin required (USD) for a position of `notional` (USD) at `max_leverage` — the
/// tier-reduced max leverage for that notional (see [`crate::Instrument::max_leverage_at`]).
pub fn maintenance_margin(notional: f64, max_leverage: u8) -> f64 {
    maintenance_margin_fraction(max_leverage) * notional.abs()
}

/// HL cross liquidation price for a single position:
///
/// ```text
/// liq = entry − side · margin_available / (|size| · (1 − MMF · side))
/// ```
///
/// `side`/`size` describe the position; `entry` is its average entry price; `margin_available` is
/// account value minus total maintenance margin (USD), the cross buffer before this position
/// liquidates. `None` when `size` is zero or the denominator vanishes. Returns the raw price as
/// `f64` (informational/risk — not an order-path value).
pub fn liquidation_price(
    entry: f64,
    side: Side,
    size: f64,
    margin_available: f64,
    max_leverage: u8,
) -> Option<f64> {
    let size = size.abs();
    if size == 0.0 {
        return None;
    }
    let sign = side.sign();
    let denom = size * (1.0 - maintenance_margin_fraction(max_leverage) * sign);
    if denom == 0.0 {
        return None;
    }
    Some(entry - sign * margin_available / denom)
}

/// Fractional distance from `mark` to `liquidation` (`|liq − mark| / mark`) — the headroom a risk
/// guard watches. `None` when `mark` is zero.
pub fn liquidation_distance(mark: f64, liquidation: f64) -> Option<f64> {
    if mark == 0.0 {
        None
    } else {
        Some((liquidation - mark).abs() / mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mmf_is_half_initial_margin_at_max_leverage() {
        assert!((maintenance_margin_fraction(50) - 0.01).abs() < 1e-12);
        assert!((maintenance_margin_fraction(20) - 0.025).abs() < 1e-12);
        assert_eq!(maintenance_margin_fraction(0), 0.0);
    }

    #[test]
    fn maintenance_margin_scales_with_notional() {
        // 1 BTC at $100k, 50x → MMF 0.01 → $1000 maintenance.
        assert!((maintenance_margin(100_000.0, 50) - 1_000.0).abs() < 1e-9);
    }

    #[test]
    fn long_liquidation_price_is_below_entry() {
        // Long 1 BTC @ 100k, 50x (MMF 0.01). account_value 5000, maint 1000 → avail 4000.
        // liq = 100000 − 1·4000/(1·(1−0.01)) = 100000 − 4040.404… = 95959.59…
        let liq = liquidation_price(100_000.0, Side::Bid, 1.0, 4_000.0, 50).unwrap();
        assert!((liq - (100_000.0 - 4_000.0 / 0.99)).abs() < 1e-6);
        assert!(liq < 100_000.0);
    }

    #[test]
    fn short_liquidation_price_is_above_entry() {
        // Short 1 BTC @ 100k, 50x. side = −1 → denom = 1·(1+0.01)=1.01.
        // liq = 100000 − (−1)·4000/1.01 = 100000 + 3960.39… = 103960.39…
        let liq = liquidation_price(100_000.0, Side::Ask, 1.0, 4_000.0, 50).unwrap();
        assert!((liq - (100_000.0 + 4_000.0 / 1.01)).abs() < 1e-6);
        assert!(liq > 100_000.0);
    }

    #[test]
    fn flat_position_has_no_liquidation() {
        assert_eq!(
            liquidation_price(100_000.0, Side::Bid, 0.0, 4_000.0, 50),
            None
        );
        assert_eq!(liquidation_distance(0.0, 95_000.0), None);
    }

    #[test]
    fn distance_is_fractional_gap() {
        let d = liquidation_distance(100_000.0, 95_000.0).unwrap();
        assert!((d - 0.05).abs() < 1e-12);
    }
}
