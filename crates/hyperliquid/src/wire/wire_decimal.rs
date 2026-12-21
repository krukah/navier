//! Round and format a fixed-point `base` mantissa into a venue `px`/`sz` wire string.

use crate::OrderWire;

/// `10^base::SCALE_DECIMALS`, mirrored because `base` keeps it private; a test pins the two together.
const SCALE: u64 = 100_000_000;
const FRAC_DIGITS: usize = 8;

impl OrderWire {
    /// A fixed-point mantissa as the venue's exact decimal string, trailing zeros stripped — the SDK's
    /// `float_to_wire` shape (HYPERLIQUID §7.3). Renders only; round prices with [`Self::round_px`].
    pub(crate) fn decimal(mantissa: i64) -> String {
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

    /// Round a price mantissa to 5 significant figures, directionally so a quote never crosses: bids
    /// round down, asks up; idempotent. The per-asset `szDecimals` cap (sub-dollar alts only) is not
    /// applied.
    pub(crate) fn round_px(mantissa: i64, is_buy: bool) -> i64 {
        const FIGS: u32 = 5;
        if mantissa == 0 {
            return 0;
        }
        let magnitude = mantissa.unsigned_abs();
        let digits = magnitude.ilog10() + 1;
        if digits <= FIGS {
            return mantissa;
        }
        let pow = 10u64.pow(digits - FIGS);
        // bid → floor the magnitude (lower px); ask → ceil (higher px) — never toward a cross.
        let rounded = (if is_buy { magnitude / pow * pow } else { magnitude.div_ceil(pow) * pow }).cast_signed();
        if mantissa < 0 { -rounded } else { rounded }
    }
}
