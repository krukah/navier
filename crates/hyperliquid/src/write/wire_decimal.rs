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
