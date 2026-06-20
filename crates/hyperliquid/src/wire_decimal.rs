//! Format a fixed-point `base` mantissa into a venue `px`/`sz` wire string.

/// `10^base::SCALE_DECIMALS` — the `i64` mantissa scale of `base::Pxx`/`base::Qty` (8 dp). Mirrored
/// here, not imported (`base` keeps it crate-private); the `inverse_of_from_decimal_str` test pins
/// the two together so any drift is caught.
const SCALE: u64 = 100_000_000;
const FRAC_DIGITS: usize = 8;

/// A fixed-point mantissa (scaled by [`SCALE`]) as the venue's exact decimal string: integer when
/// the fraction is zero, else the fraction zero-padded to 8 dp with trailing zeros stripped — the
/// same shape as the SDK's `float_to_wire` (`Decimal.normalize`, HYPERLIQUID §7.3). `base` already
/// guarantees the value is venue-valid (≤5 sig figs, ≤`MAX_DECIMALS`), so this only renders it.
pub(crate) fn wire_decimal(mantissa: i64) -> String {
    let sign = if mantissa < 0 { "-" } else { "" };
    let magnitude = mantissa.unsigned_abs();
    let int = magnitude / SCALE;
    let frac = magnitude % SCALE;
    if frac == 0 {
        format!("{sign}{int}")
    } else {
        let frac = format!("{frac:0FRAC_DIGITS$}");
        let frac = frac.trim_end_matches('0');
        format!("{sign}{int}.{frac}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_float_to_wire() {
        assert_eq!(wire_decimal(5_000_000_000_000), "50000"); // 50000.0 → integer, no dot
        assert_eq!(wire_decimal(5_000_100_000_000), "50001"); // 50001.0
        assert_eq!(wire_decimal(100_000), "0.001"); // 0.001
        assert_eq!(wire_decimal(200_000), "0.002"); // 0.002
        assert_eq!(wire_decimal(167_010_000_000), "1670.1"); // 1670.1
        assert_eq!(wire_decimal(1_470_000), "0.0147"); // 0.0147 (leading frac zero kept)
        assert_eq!(wire_decimal(1), "0.00000001"); // one tick at 8 dp
        assert_eq!(wire_decimal(0), "0");
    }

    /// `wire_decimal` is the exact inverse of `base`'s venue-string parse — this is the contract
    /// that keeps the two scales locked together regardless of `base::SCALE_DECIMALS`.
    #[test]
    fn inverse_of_from_decimal_str() {
        for mantissa in [
            1i64,
            100_000,
            200_000,
            1_470_000,
            167_010_000_000,
            5_000_100_000_000,
        ] {
            let string = wire_decimal(mantissa);
            assert_eq!(
                base::Pxx::from_decimal_str(&string).unwrap().mantissa(),
                mantissa,
                "{string}"
            );
        }
    }
}
