//! Round and format a fixed-point `base` mantissa into a venue `px`/`sz` wire string.

/// `10^base::SCALE_DECIMALS` — the `i64` mantissa scale of `base::Pxx`/`base::Qty` (8 dp). Mirrored
/// here, not imported (`base` keeps it crate-private); the `inverse_of_from_decimal_str` test pins
/// the two together so any drift is caught.
const SCALE: u64 = 100_000_000;
const FRAC_DIGITS: usize = 8;

/// A fixed-point mantissa (scaled by [`SCALE`]) as the venue's exact decimal string: integer when
/// the fraction is zero, else the fraction zero-padded to 8 dp with trailing zeros stripped — the
/// same shape as the SDK's `float_to_wire` (`Decimal.normalize`, HYPERLIQUID §7.3). Callers pass a
/// price already rounded to venue precision (see [`round_px`]); this only renders it.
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

/// Round a price mantissa to HL's **5 significant figures** (HYPERLIQUID §7.3, CONVENTIONS §1),
/// directionally so a post-only quote never crosses from rounding: the magnitude rounds **down**
/// for a bid and **up** for an ask. Integers and prices already within 5 sig figs are unchanged
/// (rounding is idempotent). The per-asset `MAX_DECIMALS − szDecimals` decimal cap binds only for
/// sub-dollar alts (not the BTC/ETH/SOL universe); threading `szDecimals` here is a follow-up.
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
    let rounded = (if is_buy {
        magnitude / pow * pow
    } else {
        magnitude.div_ceil(pow) * pow
    }) as i64;
    if mantissa < 0 { -rounded } else { rounded }
}
